public class Loader {
    public String load(String path) throws Exception {
        return path;
    }

    public void close() throws java.lang.Throwable {
    }

    public void reset() throws @Checked Exception {
    }

    public static class Archive {
        public static class Exception extends java.io.IOException {}

        public String unpack(Loader source) throws java.lang.Exception {
            return source.load("archive");
        }
    }

    public static class Directory {
        public String list(Loader source) throws Exception {
            return source.load("directory");
        }
    }

    public void reload() throws java /* platform */ . lang . @Checked Exception {
        reset();
    }
}

@java.lang.annotation.Target(java.lang.annotation.ElementType.TYPE_USE)
@interface Checked {}
