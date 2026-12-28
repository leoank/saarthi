package me.leoank.saarthi

import android.app.Application
import uniffi.saarthi_core.uniffiEnsureInitialized

/** The core is loaded here, on one thread and before anything else. The screen and [LinkService] begin at the
 *  same moment and both call it: in JNA 5.17 the first call takes a lock and a class's initialisation in either
 *  order, and two first calls could wait for each other for good, the screen black. */
class SaarthiApp : Application() {
    override fun onCreate() {
        super.onCreate()
        uniffiEnsureInitialized()
        kotlin.concurrent.thread(name = "drawings") { drawAhead(this) }
    }
}
