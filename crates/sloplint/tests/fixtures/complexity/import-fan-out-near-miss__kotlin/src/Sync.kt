package com.example.sync

import com.google.common.collect.ImmutableList
import org.apache.commons.lang3.StringUtils
import io.ktor.client.HttpClient
import com.fasterxml.jackson.databind.ObjectMapper as JsonMapper
import org.slf4j.Logger
import okhttp3.*
import arrow.core.Either
import jakarta.inject.Inject
import picocli.CommandLine
import retrofit2.Retrofit
import dagger.Module
import software.amazon.awssdk.services.s3.S3Client
import redis.clients.jedis.Jedis
import org.jooq.DSLContext
import com.google.gson.Gson as Json
import org.apache.commons.text.*
import com.example.store.Repository
import com.example.queue.*
import kotlin.collections.List
import kotlin.text.Regex
import java.time.Instant
import javax.net.ssl.SSLContext

fun syncCount(): Int = 1
