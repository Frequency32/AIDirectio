package aiditer.aid

import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG
import android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import android.hardware.biometrics.BiometricPrompt
import android.content.Context
import android.graphics.Color
import android.os.Bundle
import android.os.CancellationSignal
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.LaunchedEffect
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val brain: Brain by viewModels()

    override fun attachBaseContext(base: Context) {
        super.attachBaseContext(base)
        pinned(base)?.let(::applyOverrideConfiguration)
    }

    override fun onCreate(before: Bundle?) {
        super.onCreate(before)
        // No pictures of the chats, neither by other apps nor in the list of open apps, unless the user wants them. Tests
        // have to see the screen, except when they try this.
        val hides = !BuildConfig.TEST || intent.getBooleanExtra("hide", false)
        if (BuildConfig.TEST) Home.loses = intent.getBooleanExtra("lose", false)
        // Before the first picture of the app exists.
        hide(hides && !brain.pictures)
        enableEdgeToEdge()
        setContent {
            val night = when (brain.theme) { "light" -> false; "dark" -> true; else -> isSystemInDarkTheme() }
            LaunchedEffect(night) {
                val style = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT) { night }
                enableEdgeToEdge(style, style)
                window.isNavigationBarContrastEnforced = false
            }
            LaunchedEffect(brain.pictures) { hide(hides && !brain.pictures) }
            Look(brain.wallpaper, night) { Screens(brain, { ask(brain::unlock) }, ::ask) }
        }
        lifecycleScope.launch { repeatOnLifecycle(Lifecycle.State.STARTED) { brain.watch() } }
        // In tests the code comes from the outside, because a virtual phone has nothing to point its camera at.
        if (BuildConfig.TEST) intent.getStringExtra("code")?.let(brain::scanned)
    }

    private fun hide(yes: Boolean) = window.setFlags(if (yes) FLAG_SECURE else 0, FLAG_SECURE)

    /** Also after a short look at something else. */
    override fun onResume() {
        super.onResume()
        brain.refresh()
    }

    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        if (BuildConfig.TEST) intent.getStringExtra("code")?.let(brain::scanned)
    }

    override fun onStop() {
        // Before Android 13, another language builds the page anew. Nobody left then.
        if (!isChangingConfigurations) brain.leave()
        super.onStop()
    }

    /** Android asks for the fingerprint, face or screen lock. Only then do the keys for the computer at home work. */
    private fun ask(done: () -> Unit) {
        BiometricPrompt.Builder(this).setTitle(getString(R.string.unlock)).setAllowedAuthenticators(BIOMETRIC_STRONG or DEVICE_CREDENTIAL).build()
            .authenticate(CancellationSignal(), mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = done()
            })
    }
}
