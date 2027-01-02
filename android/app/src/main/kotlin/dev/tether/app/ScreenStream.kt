package dev.tether.app

import kotlin.math.min

object ScreenStream {
    const val DEFAULT_MAX_SIDE = 1080
    const val FALLBACK_MAX_SIDE = 720
    val VIDEO_SIDES = listOf(1600, 1280, 1080)
    const val VIDEO_FRAME_RATE = 30
    const val FRAME_INTERVAL_MS = 67L
    const val CHUNK_BYTES = 45 * 1024
    const val MAX_CHUNKS = 8
    const val MAX_FRAME_BYTES = CHUNK_BYTES * MAX_CHUNKS
    const val MAX_WS_QUEUE_BYTES = 512L * 1024L
    const val MAX_QUEUE_BEFORE_SOUND_BYTES = 128L * 1024L
    const val CHUNKS_PER_SECOND = 80.0
    const val CHUNK_BURST = 120.0
    val QUALITY_LADDER = intArrayOf(78, 65, 52, 40)

    fun fitSize(width: Int, height: Int, maxSide: Int): Pair<Int, Int> {
        val safeW = width.coerceAtLeast(2)
        val safeH = height.coerceAtLeast(2)
        val longest = maxOf(safeW, safeH)
        if (longest <= maxSide) {
            return (safeW and 1.inv()).coerceAtLeast(2) to (safeH and 1.inv()).coerceAtLeast(2)
        }
        val scale = maxSide.toDouble() / longest.toDouble()
        val outW = ((safeW * scale).toInt() and 1.inv()).coerceAtLeast(2)
        val outH = ((safeH * scale).toInt() and 1.inv()).coerceAtLeast(2)
        return outW to outH
    }

    fun alignedSize(
        width: Int,
        height: Int,
        maxSide: Int,
        widthStep: Int,
        heightStep: Int,
    ): Pair<Int, Int> {
        val (fitW, fitH) = fitSize(width, height, maxSide)
        val stepW = maxOf(2, widthStep)
        val stepH = maxOf(2, heightStep)
        return (fitW - fitW % stepW).coerceAtLeast(stepW) to
            (fitH - fitH % stepH).coerceAtLeast(stepH)
    }

    fun chunksFor(byteCount: Int): Int {
        if (byteCount <= 0) return 0
        return (byteCount + CHUNK_BYTES - 1) / CHUNK_BYTES
    }

    class ChunkBudget(
        private val perSecond: Double = CHUNKS_PER_SECOND,
        private val burst: Double = CHUNK_BURST,
    ) {
        private var tokens = burst
        private var lastMs = -1L

        fun reset(nowMs: Long) {
            tokens = burst
            lastMs = nowMs
        }

        private fun refill(nowMs: Long) {
            if (lastMs < 0L) {
                lastMs = nowMs
                return
            }
            val elapsedMs = (nowMs - lastMs).coerceAtLeast(0L)
            lastMs = nowMs
            tokens = min(burst, tokens + (elapsedMs.toDouble() / 1000.0) * perSecond)
        }

        fun tryConsume(chunks: Int, nowMs: Long): Boolean {
            refill(nowMs)
            val needed = chunks.toDouble()
            if (needed <= 0.0 || tokens < needed) return false
            tokens -= needed
            return true
        }

        fun pressure(): Double = 1.0 - (tokens / burst).coerceIn(0.0, 1.0)
    }

    class AdaptiveEncoder {
        var qualityIndex: Int = 0
            private set
        var maxSide: Int = DEFAULT_MAX_SIDE
            private set
        private var consecutiveDrops = 0
        private var calmFrames = 0

        val quality: Int get() = QUALITY_LADDER[qualityIndex]

        fun reset() {
            qualityIndex = 0
            maxSide = DEFAULT_MAX_SIDE
            consecutiveDrops = 0
            calmFrames = 0
        }

        fun recordDrop(): Boolean {
            calmFrames = 0
            consecutiveDrops++
            if (consecutiveDrops < 3) return false
            consecutiveDrops = 0
            return stepDown()
        }

        fun recordSent(pressure: Double): Boolean {
            consecutiveDrops = 0
            if (pressure > 0.6) {
                calmFrames = 0
                return stepDown()
            }
            calmFrames++
            if (calmFrames < 45 || pressure > 0.25) return false
            calmFrames = 0
            return stepUp()
        }

        fun stepDown(): Boolean {
            if (qualityIndex < QUALITY_LADDER.lastIndex) {
                qualityIndex++
                return false
            }
            if (maxSide > FALLBACK_MAX_SIDE) {
                maxSide = FALLBACK_MAX_SIDE
                return true
            }
            return false
        }

        private fun stepUp(): Boolean {
            if (qualityIndex > 0) {
                qualityIndex--
                return false
            }
            if (maxSide < DEFAULT_MAX_SIDE) {
                maxSide = DEFAULT_MAX_SIDE
                return true
            }
            return false
        }
    }

    class VideoPace {
        private class Sent(val frame: UInt, val at: Long)

        private val unseen = ArrayDeque<Sent>()
        private var quickest = Long.MAX_VALUE
        private var changedAt = Long.MIN_VALUE / 2

        var bitRate = START_BIT_RATE
            private set

        fun reset() {
            unseen.clear()
            quickest = Long.MAX_VALUE
            changedAt = Long.MIN_VALUE / 2
            bitRate = START_BIT_RATE
        }

        fun isBehind(now: Long): Boolean = lag(now) >= LONGEST_UNSEEN_MS

        fun hasCaughtUp(now: Long): Boolean = lag(now) < LONGEST_UNSEEN_MS / 2

        private fun lag(now: Long): Long {
            val oldest = unseen.firstOrNull() ?: return 0
            val usual = quickest.takeIf { it != Long.MAX_VALUE } ?: 0
            return now - oldest.at - usual
        }

        fun sent(frame: UInt, now: Long) {
            unseen.addLast(Sent(frame, now))
        }

        fun seen(frame: UInt, now: Long): Boolean {
            if (unseen.none { it.frame == frame }) return false
            var sent = unseen.removeFirst()
            while (sent.frame != frame) sent = unseen.removeFirst()
            val delay = now - sent.at
            quickest = min(quickest, delay)
            val late = delay - quickest
            return when {
                late > LATE_MS -> slower(now)
                late < CALM_MS -> faster(now)
                else -> false
            }
        }

        fun slower(now: Long): Boolean {
            if (now - changedAt < SLOWER_EVERY_MS) return false
            return change(bitRate * 7 / 10, now)
        }

        private fun faster(now: Long): Boolean {
            if (now - changedAt < FASTER_EVERY_MS) return false
            return change(bitRate * 6 / 5, now)
        }

        private fun change(next: Int, now: Long): Boolean {
            changedAt = now
            val before = bitRate
            bitRate = next.coerceIn(MIN_BIT_RATE, MAX_BIT_RATE)
            return bitRate != before
        }

        companion object {
            const val START_BIT_RATE = 3_000_000
            const val MIN_BIT_RATE = 400_000
            const val MAX_BIT_RATE = 4_000_000
            const val LONGEST_UNSEEN_MS = 400L
            const val LATE_MS = 150L
            const val CALM_MS = 50L
            const val SLOWER_EVERY_MS = 1_000L
            const val FASTER_EVERY_MS = 3_000L
        }
    }
}
