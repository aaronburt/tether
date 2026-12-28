package dev.tether.app

import android.view.View
import com.journeyapps.barcodescanner.CaptureActivity
import com.journeyapps.barcodescanner.DecoratedBarcodeView

class ScanActivity : CaptureActivity() {
    override fun initializeContent(): DecoratedBarcodeView {
        setContentView(R.layout.scan)
        findViewById<View>(R.id.cancel).setOnClickListener { finish() }
        return findViewById(R.id.scanner)
    }
}
