package dev.nimrag.app.ui.shell.logic

import dev.nimrag.app.engine.auth.logic.AuthPhase
import dev.nimrag.app.model.WebMode

/** What the web area of the shell shows. */
enum class WebSource {
    /** The real server's web app (needs a live session). */
    Remote,

    /** The phone's own copy (the local server): signed in by the app itself, no account screens. */
    Local,

    /** The native sign-in screen: server address, username, password, code. */
    SignIn,

    /** The native unlock screen: fingerprint or password. */
    Unlock,

    /** The first check of the session is still running: nothing to show yet. */
    Checking,
}

/** What the screen's own check of the server (`GET /api/health`, 2.5 s) found last. */
enum class ServerCheck {
    /** Not asked yet (or not worth asking). */
    Unknown,

    /** The server answered. */
    Ok,

    /** No answer in time, no lookup or connect, or a 5xx. */
    Failed,
}

/**
 * Pure rule for the web view's source (no Android types).
 *
 * The real server is the source of truth (history, edits, desktop parity), so it wins whenever
 * it is reachable and has everything. The phone's own copy (the local server) is used when it is
 * the better or the only choice: no usable network, the server failed to answer this session, the
 * engine saw it fail in the last minute ([serverDown]), the screen's own check failed, or
 * uploads are still pending (the phone holds data the server does not have yet). Changes made
 * offline count as pending too (callers pass files plus changes): the server's page would not show
 * them. The choice is made when the web view is (re)created, never while a page is open.
 *
 * Showing the server also needs an account: with no live session the answer is the native
 * sign-in screen (signed out) or unlock screen (locked), never the web app's own login page. The
 * phone's own copy needs none of that.
 */
object WebSourcePolicy {
    fun choose(
        mode: WebMode,
        localReady: Boolean,
        remoteConfigured: Boolean,
        online: Boolean,
        remoteFailed: Boolean,
        pendingUploads: Int,
        auth: AuthPhase = AuthPhase.SignedIn,
        serverDown: Boolean = false,
        check: ServerCheck = ServerCheck.Unknown,
    ): WebSource {
        val wanted = wanted(mode, localReady, remoteConfigured, online, remoteFailed || serverDown || check == ServerCheck.Failed, pendingUploads)
        if (wanted == WebSource.Local) return WebSource.Local
        return remoteFor(auth)
    }

    /**
     * The one exception to "never while a page is open": the server's page is showing, but files
     * wait on the phone and the last upload failed (or uploads wait for an allowed network). The
     * server cannot show what the phone has, and its page may only show errors, so the phone's own
     * copy takes over at once.
     */
    fun switchToLocalNow(
        onLocal: Boolean,
        localReady: Boolean,
        forceRemote: Boolean,
        pendingUploads: Int,
        uploadsStuck: Boolean,
    ): Boolean = localReady && !onLocal && !forceRemote && pendingUploads > 0 && uploadsStuck

    /**
     * On returning to the app: the phone's copy is showing, but every file reached the server and
     * the last upload worked, so the server (which has the whole history) is the better choice again.
     * It must also have answered the screen's check ([check] is [ServerCheck.Ok]).
     */
    fun backToServerOnResume(
        onLocal: Boolean,
        remoteConfigured: Boolean,
        online: Boolean,
        pendingUploads: Int,
        uploadsStuck: Boolean,
        check: ServerCheck = ServerCheck.Ok,
    ): Boolean = onLocal && remoteConfigured && online && pendingUploads == 0 && !uploadsStuck && check == ServerCheck.Ok

    /**
     * Whether to ask the server now: the phone's copy is ready, a server is configured, the web
     * source is automatic and the network is usable. Throttled by the caller (every 30 s at most).
     */
    fun shouldCheckServer(mode: WebMode, localReady: Boolean, remoteConfigured: Boolean, online: Boolean): Boolean =
        mode == WebMode.Auto && localReady && remoteConfigured && online

    /** The check may run again: [CHECK_MIN_GAP_MS] since the last one started (a clock gone backwards counts as due). */
    fun checkDue(lastStartMs: Long, nowMs: Long): Boolean =
        lastStartMs <= 0L || nowMs < lastStartMs || nowMs - lastStartMs >= CHECK_MIN_GAP_MS

    const val CHECK_MIN_GAP_MS = 30_000L

    /**
     * The screen is on the server's page and the server did not answer (the engine saw it fail, or
     * the check failed): log it and make the phone's copy stay for this run. Only once per switch.
     */
    fun serverNotAnswering(onLocal: Boolean, alreadyFailed: Boolean, serverDown: Boolean, check: ServerCheck): Boolean =
        onLocal && !alreadyFailed && (serverDown || check == ServerCheck.Failed)

    /** The server's web app, or the account screen that has to come first. */
    fun remoteFor(auth: AuthPhase): WebSource = when (auth) {
        AuthPhase.SignedIn -> WebSource.Remote
        AuthPhase.SignedOut -> WebSource.SignIn
        AuthPhase.Locked -> WebSource.Unlock
        AuthPhase.Starting -> WebSource.Checking
    }

    private fun wanted(
        mode: WebMode,
        localReady: Boolean,
        remoteConfigured: Boolean,
        online: Boolean,
        remoteFailed: Boolean,
        pendingUploads: Int,
    ): WebSource {
        if (!localReady) return WebSource.Remote
        if (!remoteConfigured) return WebSource.Local
        return when (mode) {
            WebMode.Local -> WebSource.Local
            WebMode.Remote -> WebSource.Remote
            WebMode.Auto -> if (!online || remoteFailed || pendingUploads > 0) WebSource.Local else WebSource.Remote
        }
    }
}
