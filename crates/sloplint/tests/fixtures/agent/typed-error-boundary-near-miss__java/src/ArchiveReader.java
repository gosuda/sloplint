import archive.Exception;

public class ArchiveReader {
    public void open(String path) throws Exception {
        if (path.isBlank()) {
            throw new Exception("Missing archive path");
        }
    }
}
