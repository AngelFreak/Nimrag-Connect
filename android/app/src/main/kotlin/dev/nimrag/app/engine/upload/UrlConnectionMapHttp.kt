package dev.nimrag.app.engine.upload

import dev.nimrag.app.engine.logic.MapDownload
import dev.nimrag.app.engine.logic.MapHead
import dev.nimrag.app.engine.logic.MapHttp
import dev.nimrag.app.engine.logic.Reachability
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL

/**
 * [MapHttp] over `HttpURLConnection`, set up like the other server clients (no redirects, no
 * caches, the Bearer token only in the header). The map is off the sync path, so the connect
 * timeout is 5 s like the uploads' and reads wait 30 s. [abort] cuts a running request (the
 * network changed), which makes a blocked read throw.
 */
class UrlConnectionMapHttp(private val reach: Reachability) : MapHttp {
    @Volatile private var current: HttpURLConnection? = null

    override fun head(url: String, token: String): MapHead {
        val conn = open(url, "HEAD", token)
        try {
            val code = conn.responseCode
            reach.reportSuccess()
            return MapHead(code, conn.getHeaderFieldLong("Content-Length", -1L), conn.getHeaderField("ETag"), conn.getHeaderField("Last-Modified"))
        } catch (e: IOException) {
            reach.report(e)
            throw e
        } finally {
            conn.disconnect()
            current = null
        }
    }

    override fun get(url: String, token: String, from: Long, ifRange: String?): MapDownload {
        val conn = open(url, "GET", token)
        try {
            if (from > 0L) {
                conn.setRequestProperty("Range", "bytes=$from-")
                if (ifRange != null) conn.setRequestProperty("If-Range", ifRange)
            }
            val code = conn.responseCode
            reach.reportSuccess()
            val stream = if (code >= 400) conn.errorStream else conn.inputStream
            return object : MapDownload {
                override val status = code
                override val etag: String? = conn.getHeaderField("ETag")
                override val lastModified: String? = conn.getHeaderField("Last-Modified")
                override val contentLength: Long = conn.getHeaderFieldLong("Content-Length", -1L)
                override val contentRange: String? = conn.getHeaderField("Content-Range")
                override val body: InputStream = stream ?: InputStream.nullInputStream()

                override fun close() {
                    runCatching { stream?.close() }
                    conn.disconnect()
                    current = null
                }
            }
        } catch (e: IOException) {
            reach.report(e)
            conn.disconnect()
            current = null
            throw e
        }
    }

    /** Ends the request that is running, if any. Safe from any thread. */
    fun abort() {
        current?.disconnect()
    }

    private fun open(url: String, method: String, token: String): HttpURLConnection {
        val conn = URL(url).openConnection() as HttpURLConnection
        conn.requestMethod = method
        conn.connectTimeout = CONNECT_TIMEOUT_MS
        conn.readTimeout = READ_TIMEOUT_MS
        conn.instanceFollowRedirects = false
        conn.useCaches = false
        conn.setRequestProperty("Authorization", "Bearer $token")
        // The file is already compressed tiles; a gzip layer would only break the byte ranges.
        conn.setRequestProperty("Accept-Encoding", "identity")
        current = conn
        return conn
    }

    private companion object {
        const val CONNECT_TIMEOUT_MS = 5_000
        const val READ_TIMEOUT_MS = 30_000
    }
}
