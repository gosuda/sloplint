package imported

import rebound.java

class ImportedRootTest {
    fun usesFake() {
        java.lang.Thread.sleep(10)
    }
}
