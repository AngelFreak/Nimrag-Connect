package dev.nimrag.app.ui.shell.logic

import dev.nimrag.app.engine.auth.logic.AuthPhase
import dev.nimrag.app.model.WebMode
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

class WebSourcePolicyTest {
    private fun choose(
        mode: WebMode = WebMode.Auto,
        localReady: Boolean = true,
        remoteConfigured: Boolean = true,
        online: Boolean = true,
        remoteFailed: Boolean = false,
        pending: Int = 0,
        auth: AuthPhase = AuthPhase.SignedIn,
    ) = WebSourcePolicy.choose(mode, localReady, remoteConfigured, online, remoteFailed, pending, auth)

    @Test
    fun publicBuildAlwaysUsesTheServer() {
        assertEquals(WebSource.Remote, choose(localReady = false, online = false))
        assertEquals(WebSource.Remote, choose(localReady = false, mode = WebMode.Local))
    }

    @Test
    fun noServerAddressUsesThePhone() {
        assertEquals(WebSource.Local, choose(remoteConfigured = false))
    }

    @Test
    fun autoPrefersTheServerWhenEverythingIsFine() {
        assertEquals(WebSource.Remote, choose())
    }

    @Test
    fun autoFallsBackToThePhone() {
        assertEquals(WebSource.Local, choose(online = false))
        assertEquals(WebSource.Local, choose(remoteFailed = true))
        assertEquals(WebSource.Local, choose(pending = 3))
    }

    @Test
    fun theServerNeedsASession() {
        assertEquals(WebSource.SignIn, choose(auth = AuthPhase.SignedOut))
        assertEquals(WebSource.Unlock, choose(auth = AuthPhase.Locked))
        assertEquals(WebSource.Checking, choose(auth = AuthPhase.Starting))
        // Also in a public build and with no server address saved: the sign-in asks for it.
        assertEquals(WebSource.SignIn, choose(localReady = false, remoteConfigured = false, auth = AuthPhase.SignedOut))
    }

    @Test
    fun thePhonesOwnCopyNeedsNoAccount() {
        for (phase in AuthPhase.entries) {
            assertEquals(WebSource.Local, choose(online = false, auth = phase), phase.name)
            assertEquals(WebSource.Local, choose(remoteConfigured = false, auth = phase), phase.name)
            assertEquals(WebSource.Local, choose(mode = WebMode.Local, auth = phase), phase.name)
        }
    }

    @Test
    fun aChosenServerStillNeedsASession() {
        assertEquals(WebSource.SignIn, choose(mode = WebMode.Remote, online = false, auth = AuthPhase.SignedOut))
        assertEquals(WebSource.Unlock, choose(mode = WebMode.Remote, auth = AuthPhase.Locked))
    }

    @Test
    fun remoteForMapsEachPhase() {
        assertEquals(WebSource.Remote, WebSourcePolicy.remoteFor(AuthPhase.SignedIn))
        assertEquals(WebSource.SignIn, WebSourcePolicy.remoteFor(AuthPhase.SignedOut))
        assertEquals(WebSource.Unlock, WebSourcePolicy.remoteFor(AuthPhase.Locked))
        assertEquals(WebSource.Checking, WebSourcePolicy.remoteFor(AuthPhase.Starting))
    }

    @Test
    fun overrideWins() {
        assertEquals(WebSource.Local, choose(mode = WebMode.Local))
        assertEquals(WebSource.Remote, choose(mode = WebMode.Remote, online = false))
    }

    @Test
    fun aStuckUploadSwitchesAnOpenServerPageToThePhone() {
        fun now(onLocal: Boolean = false, localReady: Boolean = true, force: Boolean = false, pending: Int = 2, stuck: Boolean = true) =
            WebSourcePolicy.switchToLocalNow(onLocal, localReady, force, pending, stuck)
        assertEquals(true, now())
        assertEquals(false, now(onLocal = true))
        assertEquals(false, now(localReady = false))
        assertEquals(false, now(force = true))
        assertEquals(false, now(pending = 0))
        assertEquals(false, now(stuck = false))
    }

    @Test
    fun theServerComesBackOnResumeOnceEverythingIsUploaded() {
        fun back(onLocal: Boolean = true, remote: Boolean = true, online: Boolean = true, pending: Int = 0, stuck: Boolean = false) =
            WebSourcePolicy.backToServerOnResume(onLocal, remote, online, pending, stuck)
        assertEquals(true, back())
        assertEquals(false, back(onLocal = false))
        assertEquals(false, back(remote = false))
        assertEquals(false, back(online = false))
        assertEquals(false, back(pending = 1))
        assertEquals(false, back(stuck = true))
    }

    private fun chooseWith(serverDown: Boolean = false, check: ServerCheck = ServerCheck.Unknown, auth: AuthPhase = AuthPhase.SignedIn) =
        WebSourcePolicy.choose(WebMode.Auto, true, true, true, false, 0, auth, serverDown, check)

    @Test
    fun anEngineThatSawTheServerFailChoosesThePhoneWithoutWaitingForTheCheck() {
        assertEquals(WebSource.Local, chooseWith(serverDown = true))
        // Even while the first check of the session is still running: no "Checking" screen.
        assertEquals(WebSource.Local, chooseWith(serverDown = true, auth = AuthPhase.Starting))
        assertEquals(WebSource.Local, chooseWith(serverDown = true, auth = AuthPhase.SignedOut))
    }

    @Test
    fun aFailedCheckChoosesThePhoneAnOkOrUnknownOneDoesNot() {
        assertEquals(WebSource.Local, chooseWith(check = ServerCheck.Failed))
        assertEquals(WebSource.Remote, chooseWith(check = ServerCheck.Ok))
        assertEquals(WebSource.Remote, chooseWith(check = ServerCheck.Unknown))
        assertEquals(WebSource.Checking, chooseWith(check = ServerCheck.Ok, auth = AuthPhase.Starting))
    }

    @Test
    fun theOverridesIgnoreTheCheck() {
        assertEquals(WebSource.Remote, WebSourcePolicy.choose(WebMode.Remote, true, true, true, false, 0, AuthPhase.SignedIn, true, ServerCheck.Failed))
        assertEquals(WebSource.Local, WebSourcePolicy.choose(WebMode.Local, true, true, true, false, 0, AuthPhase.SignedIn, false, ServerCheck.Ok))
        // A public build has no copy to fall back on.
        assertEquals(WebSource.Remote, WebSourcePolicy.choose(WebMode.Auto, false, true, true, false, 0, AuthPhase.SignedIn, true, ServerCheck.Failed))
    }

    @Test
    fun theServerComesBackOnlyAfterAnOkCheck() {
        fun back(check: ServerCheck) = WebSourcePolicy.backToServerOnResume(true, true, true, 0, false, check)
        assertEquals(true, back(ServerCheck.Ok))
        assertEquals(false, back(ServerCheck.Failed))
        assertEquals(false, back(ServerCheck.Unknown))
    }

    @Test
    fun theCheckRunsOnlyWhenItCanChangeTheChoice() {
        fun should(mode: WebMode = WebMode.Auto, local: Boolean = true, remote: Boolean = true, online: Boolean = true) =
            WebSourcePolicy.shouldCheckServer(mode, local, remote, online)
        assertEquals(true, should())
        assertEquals(false, should(mode = WebMode.Local))
        assertEquals(false, should(mode = WebMode.Remote))
        assertEquals(false, should(local = false))
        assertEquals(false, should(remote = false))
        assertEquals(false, should(online = false))
    }

    @Test
    fun theCheckIsThrottledToEvery30Seconds() {
        assertEquals(true, WebSourcePolicy.checkDue(0L, 1_000L))
        assertEquals(false, WebSourcePolicy.checkDue(10_000L, 39_999L))
        assertEquals(true, WebSourcePolicy.checkDue(10_000L, 40_000L))
        assertEquals(true, WebSourcePolicy.checkDue(50_000L, 10_000L)) // clock went backwards
    }

    @Test
    fun theSwitchIsNotedOnceWhenTheServerDidNotAnswer() {
        fun noted(onLocal: Boolean = true, already: Boolean = false, down: Boolean = false, check: ServerCheck = ServerCheck.Unknown) =
            WebSourcePolicy.serverNotAnswering(onLocal, already, down, check)
        assertEquals(true, noted(down = true))
        assertEquals(true, noted(check = ServerCheck.Failed))
        assertEquals(false, noted(already = true, down = true))
        assertEquals(false, noted(onLocal = false, down = true))
        assertEquals(false, noted(check = ServerCheck.Ok))
    }
}
