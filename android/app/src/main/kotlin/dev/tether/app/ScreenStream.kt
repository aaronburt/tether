package dev.tether.app

import kotlin.math.min

object ScreenStream {
    const val DEFAULT_MAX_SIDE = 1080
    const val FALLBACK_MAX_SIDE = 720
    const val FRAME_INTERVAL_MS = 67L
    const val CHUNK_BYTES = 45 * 1024
    const val MAX_CHUNKS = 8
    const val MAX_FRAME_BYTES = CHUNK_BYTES * MAX_CHUNKS
    const val MAX_WS_QUEUE_BYTES = 512L * 1024L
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
}
