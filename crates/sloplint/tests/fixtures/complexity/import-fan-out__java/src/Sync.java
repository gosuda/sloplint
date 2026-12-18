package app.sync;

import com.google.common.collect.ImmutableList;
import org.apache.commons.lang3.StringUtils;
import io.netty.channel.Channel;
import com.fasterxml.jackson.databind.ObjectMapper;
import org.slf4j.Logger;
import reactor.core.publisher.Mono;
import okhttp3.OkHttpClient;
import lombok.Value;
import jakarta.inject.Inject;
import picocli.CommandLine;
import retrofit2.Retrofit;
import dagger.Module;
import software.amazon.awssdk.services.s3.S3Client;
import redis.clients.jedis.Jedis;
import org.jooq.DSLContext;

public class Sync {
    public int count() {
        return 1;
    }
}
