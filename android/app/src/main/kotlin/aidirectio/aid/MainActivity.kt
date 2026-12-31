package aidirectio.aid

import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG
import android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import android.hardware.biometrics.BiometricPrompt
import android.os.Bundle
import android.os.CancellationSignal
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val brain: Brain by viewModels()

    override fun onCreate(before: Bundle?) {
        super.onCreate(before)
        // No pictures of the chats, neither by other apps nor in the list of open apps. Tests have to see the screen.
        if (!BuildConfig.TEST) window.setFlags(FLAG_SECURE, FLAG_SECURE)
        enableEdgeToEdge()
        window.isNavigationBarContrastEnforced = false
        setContent { Look(brain.wallpaper) { Screens(brain, ::unlock) } }
        lifecycleScope.launch { repeatOnLifecycle(Lifecycle.State.STARTED) { brain.watch() } }
        // In tests the code comes from the outside, because a virtual phone has nothing to point its camera at.
        if (BuildConfig.TEST) intent.getStringExtra("code")?.let(brain::scanned)
    }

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
        brain.leave()
        super.onStop()
    }

    /** Android asks for the fingerprint, face or screen lock. Only then do the keys for the computer at home work. */
    private fun unlock() {
        BiometricPrompt.Builder(this).setTitle(getString(R.string.unlock)).setAllowedAuthenticators(BIOMETRIC_STRONG or DEVICE_CREDENTIAL).build()
            .authenticate(CancellationSignal(), mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = brain.unlock()
            })
    }
}
