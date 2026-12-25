package me.leoank.saarthi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HubsJsonTest {
    private val seal: (String) -> String = { it.reversed() + "#" }
    private val open: (String) -> String = { it.removeSuffix("#").reversed() }
    private val hub = HubProfile("1", "home", "http://hub:7700", "secret-token", tailnetKey = "secret-key", tailnetHost = "phone", tailnetEpoch = 5)

    @Test
    fun noSecretIsStoredInPlainText() {
        val json = HubsJson.write(listOf(hub), seal)
        assertFalse(json, "secret-token" in json || "secret-key" in json)
        assertEquals(listOf(hub) to false, HubsJson.read(json, open))
    }

    @Test
    fun aTokenOfAnEarlierAppIsReadAndToldOf() {
        val (hubs, plain) = HubsJson.read("""[{"id":"1","name":"home","address":"http://hub:7700","token":"secret-token","tailnet_key":"yek-terces#","tailnet_host":"phone","tailnet_epoch":5}]""", open)
        assertEquals(listOf(hub), hubs)
        assertTrue(plain)
    }

    @Test
    fun aPhoneThatCannotSealKeepsItsHubs() {
        val plainOnly = hub.copy(tailnetKey = "", tailnetHost = "", tailnetEpoch = 0)
        val json = HubsJson.write(listOf(plainOnly)) { error("no keystore") }
        assertEquals(listOf(plainOnly) to true, HubsJson.read(json, open))
    }
}
