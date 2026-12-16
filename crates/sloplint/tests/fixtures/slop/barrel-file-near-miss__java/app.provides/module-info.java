module app.provides {
    requires transitive app.mid;
    provides app.core.Shape with app.provides.Square;
}
