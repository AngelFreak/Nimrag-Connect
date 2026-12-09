package dev.nimrag.app.model

/**
 * Where the offline map stands (Watch tab, Data retention, "Offline map"). The choice itself is
 * [Settings.offlineMap]: On (Wi-Fi only) by default, or Off. With it On the server's map is copied
 * to the phone over an unmetered network, so activity maps have a map without a network.
 */
enum class OfflineMapPhase {
    /** The choice is Off. */
    Off,

    /** On, nothing to show yet (checking, or checked and no copy). */
    Pending,

    /** On, a download is running ([OfflineMapStatus.percent]). */
    Downloading,

    /** On, the copy is on the phone ([OfflineMapStatus.bytes]). */
    Ready,

    /** On, and there is no copy until the phone is on Wi-Fi (or another unmetered network). */
    WaitsForWifi,

    /** On, and there is no copy until the phone is signed in to a server. */
    WaitsForSignIn,

    /** On, the copy does not fit: [OfflineMapStatus.needBytes] against [OfflineMapStatus.freeBytes]. */
    NoSpace,

    /** On, but the server has no map. An older copy, if any, is kept. */
    NoMapOnServer,
}

data class OfflineMapStatus(
    val phase: OfflineMapPhase = OfflineMapPhase.Off,
    /** Bytes on the phone ([OfflineMapPhase.Ready]) or downloaded so far ([OfflineMapPhase.Downloading]). */
    val bytes: Long = 0L,
    /** 0 to 99 while downloading. */
    val percent: Int = 0,
    /** [OfflineMapPhase.NoSpace]: free space the copy needs (the file and a margin). */
    val needBytes: Long = 0L,
    /** [OfflineMapPhase.NoSpace]: free space on the phone now. */
    val freeBytes: Long = 0L,
)

object OfflineMapText {
    /** "On · needs 280 MB free (120 MB free)": what is missing, in whole MB (the need rounded up, the free space down). */
    fun noSpace(needBytes: Long, freeBytes: Long): String {
        val need = (needBytes + 999_999L) / 1_000_000L
        val free = freeBytes.coerceAtLeast(0L) / 1_000_000L
        return "On · needs $need MB free ($free MB free)"
    }
}
