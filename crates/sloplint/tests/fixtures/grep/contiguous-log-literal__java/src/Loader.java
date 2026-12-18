public class Loader {
    public void load(String path) {
        logger.info(path);
        logger.info("oops");
        logger.info("\uuuuuuuu0041" + path);
        logger.info("""
\uuuuuuuu0041
""" + path);
        logger.info("""
searchable\uuuu0041
""" + path);
    }
}
