package app.sync

import com.google.common.collect.ImmutableList
import org.apache.commons.lang3.StringUtils
import io.ktor.client.HttpClient
import com.fasterxml.jackson.databind.ObjectMapper as JsonMapper
import org.slf4j.Logger
import kotlinx.coroutines.flow.Flow
import okhttp3.*
import arrow.core.Either
import jakarta.inject.Inject
import picocli.CommandLine
import retrofit2.Retrofit
import dagger.Module
import software.amazon.awssdk.services.s3.S3Client
import redis.clients.jedis.Jedis
import org.jooq.DSLContext

fun syncCount(): Int = 1
