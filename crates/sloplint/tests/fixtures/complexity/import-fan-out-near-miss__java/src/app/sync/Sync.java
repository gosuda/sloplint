package app.sync;

import java.util.List;
import javax.net.ssl.SSLContext;
import jdk.jfr.Event;
import sun.misc.Unsafe;
import org.w3c.dom.Document;
import org.xml.sax.InputSource;
import com.sun.net.httpserver.HttpServer;
import app.store.Repo;
import app.queue.Jobs;
import com.google.common.collect.ImmutableList;
import com.google.gson.Gson;
import org.apache.commons.lang3.StringUtils;
import org.apache.http.client.HttpClient;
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

public class Sync {
    public int count() {
        return 1;
    }
}
