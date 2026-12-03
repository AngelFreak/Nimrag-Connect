package dev.nimrag.app.engine.store

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import dev.nimrag.app.engine.logic.UploadPolicy

/**
 * The active network as [UploadPolicy.NetworkInfo], read from the system. Shared by the upload
 * rule, [dev.nimrag.app.engine.logic.Reachability] and the offline map. Safe from any thread.
 */
class NetworkProbe(context: Context) {
    val connectivity: ConnectivityManager = context.getSystemService(ConnectivityManager::class.java)

    /** The active network, or null when there is none (or the app may not look). */
    fun current(): UploadPolicy.NetworkInfo? = try {
        val network = connectivity.activeNetwork
        val caps = network?.let { connectivity.getNetworkCapabilities(it) }
        if (caps == null) null else infoOf(caps)
    } catch (_: SecurityException) {
        null
    }

    fun infoOf(caps: NetworkCapabilities): UploadPolicy.NetworkInfo {
        val vpn = caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
        return UploadPolicy.NetworkInfo(
            hasInternet = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET),
            unmetered = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED),
            vpn = vpn,
            validated = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED),
            underlyingValidated = vpn && anyUnderlyingValidated(),
        )
    }

    /** Some network that is not a VPN has Internet and is validated (what a VPN runs over). */
    @Suppress("DEPRECATION")
    private fun anyUnderlyingValidated(): Boolean = try {
        connectivity.allNetworks.any { n ->
            val c = connectivity.getNetworkCapabilities(n) ?: return@any false
            !c.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
                c.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) &&
                c.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
        }
    } catch (_: SecurityException) {
        false
    }
}
