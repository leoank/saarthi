package me.leoank.saarthi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.saarthi_core.InviteInfo

class HubsJsonTest {
    private val seal: (String) -> String = { it.reversed() + "#" }
    private val open: (String) -> String = { it.removeSuffix("#").reversed() }
    private val hub = HubProfile("1", "home", "http://hub:7700", "secret-token", tailnetKey = "secret-key", tailnetHost = "phone", tailnetEpoch = 5, person = "mira")

    @Test
    fun noSecretIsStoredInPlainText() {
        val json = HubsJson.write(listOf(hub), seal)
        assertFalse(json, "secret-token" in json || "secret-key" in json)
        assertEquals(listOf(hub) to false, HubsJson.read(json, open))
    }

    @Test
    fun aTokenOfAnEarlierAppIsReadAndToldOf() {
        val (hubs, plain) = HubsJson.read("""[{"id":"1","name":"home","address":"http://hub:7700","token":"secret-token","tailnet_key":"yek-terces#","tailnet_host":"phone","tailnet_epoch":5,"person":"mira"}]""", open)
        assertEquals(listOf(hub), hubs)
        assertTrue(plain)
    }

    @Test
    fun aHubSaysAsWhomOnlyWhereAnotherWayLeadsThereToo() {
        val ines = hub.copy(id = "2", address = "http://hub:7700/ ", person = "ines")
        val other = hub.copy(id = "3", address = "http://else:7700", person = "ines")
        assertEquals("", listOf(hub, other).asWhom(hub))
        val all = listOf(hub, ines, other)
        assertEquals(listOf("mira", "ines", ""), all.map { all.asWhom(it) })
        // Two devices of one person are told apart by nothing that this could say.
        assertEquals("", listOf(hub, hub.copy(id = "4")).asWhom(hub))
    }

    /** An answer that was lost is asked for again with the same secret, by an app that was killed in between. */
    @Test
    fun whatWasAskedOfAnInviteIsReadAsItWasWritten() {
        val asked = Asked("ab12", "sc_1", "7", true, InviteInfo("home", "mira", "", 99))
        val read = Asked.read(asked.write())!!
        assertEquals(listOf(asked.code, asked.secret, asked.id, asked.tailnet, asked.info), listOf(read.code, read.secret, read.id, read.tailnet, read.info))
        assertEquals(null, Asked.read("{}"))
    }

    @Test
    fun aPhoneThatCannotSealKeepsItsHubs() {
        val plainOnly = hub.copy(tailnetKey = "", tailnetHost = "", tailnetEpoch = 0)
        val json = HubsJson.write(listOf(plainOnly)) { error("no keystore") }
        assertEquals(listOf(plainOnly) to true, HubsJson.read(json, open))
    }
}
