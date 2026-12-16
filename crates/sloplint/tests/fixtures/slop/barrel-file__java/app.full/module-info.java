/* Everything a client needs, in one requirement. */
@Deprecated(since = "2")
module app.full {
    requires transitive app.core;
    // the aggregated surface
    requires static transitive app . /* aggregated */ mid;
}
