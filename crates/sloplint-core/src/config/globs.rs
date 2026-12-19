pub(super) const DEFAULT_EXCLUDE: &str = "**/node_modules/**,**/target/**,**/vendor/**,**/dist/**,**/build/**,**/.venv/**,**/venv/**,**/__pycache__/**,**/*.d.ts,**/.git/**,**/.sloplint/**";

pub(super) const DEFAULT_TEST_GLOBS: &[&str] = &[
    "**/tests/**",
    "**/test/**",
    "**/__tests__/**",
    "**/*_test.go",
    "**/*_test.lgo",
    "**/test_*.py",
    "**/*_test.py",
    "**/*.test.ts",
    "**/*.test.tsx",
    "**/*.spec.ts",
    "**/*.spec.tsx",
    "**/*_test.c",
    "**/test_*.c",
    "**/*_test.cc",
    "**/*_test.cpp",
    "**/*_test.cxx",
    "**/*_unittest.cc",
    "**/test_*.cc",
    "**/test_*.cpp",
    "**/*Tests.m",
    "**/*Tests.cs",
    "**/*Test.cs",
    "**/*.Tests/**",
    "**/*_test.dart",
    "**/*Spec.scala",
    "**/*Test.scala",
    "**/*Suite.scala",
    "**/*.test.js",
    "**/*.test.jsx",
    "**/*.test.mjs",
    "**/*.test.cjs",
    "**/*.spec.js",
    "**/*.spec.jsx",
    "**/*.spec.mjs",
    "**/*.spec.cjs",
    "**/*Test.java",
    "**/*Tests.java",
    "**/*Test.kt",
    "**/*Tests.kt",
    "**/src/{android,androidDevice,androidHost,androidInstrumented,androidUnit,jvm}Test/{java,kotlin}/**/*.kt",
    "**/src/{android,androidDevice,androidHost,androidInstrumented,androidUnit,jvm}Test/java/**/*.java",
    "**/src/{common,js,web,wasmJs,wasmWasi,native,apple,androidNative,ios,linux,macos,mingw,tvos,watchos}Test/kotlin/**/*.kt",
    "**/src/{androidNativeArm32,androidNativeArm64,androidNativeX64,androidNativeX86,linuxArm32Hfp,linuxArm64,linuxX64,mingwX64}Test/kotlin/**/*.kt",
    "**/src/{iosArm64,iosSimulatorArm64,iosX64,macosArm64,macosX64,tvosArm64,tvosSimulatorArm64,tvosX64,watchosArm32,watchosArm64,watchosDeviceArm64,watchosSimulatorArm64,watchosX64}Test/kotlin/**/*.kt",
    "**/Tests/**",
    "**/*Tests.swift",
    "**/*Test.php",
    "**/*_spec.rb",
    "**/*_test.rb",
    "**/spec/**",
    "**/*.bats",
    "**/test_*.sh",
    "**/*_test.sh",
    "**/tests/**/*.sh",
    "**/*.Tests.ps1",
    "**/*.tests.ps1",
    "**/tests/**/*.ps1",
    "**/test.rkt",
    "**/tests.rkt",
    "**/test.rktl",
    "**/tests.rktl",
    "**/test.rktd",
    "**/tests.rktd",
];

pub(super) const DEFAULT_BENCH_GLOBS: &str = "**/benches/**,**/bench/**,**/benchmarks/**,**/benchmark/**,**/fuzz/**,**/fuzz_targets/**,**/*_bench.rs,**/*.bench.ts,**/*.bench.tsx,**/*.bench.js,**/*.bench.mjs,**/*_bench.py,**/bench_*.py,**/*_benchmark.cc,**/*_benchmark.cpp,**/*_bench.cc,**/*_bench.cpp,**/*_fuzzer.cc,**/*_fuzzer.cpp,**/src/jmh/**";

pub(super) const DEFAULT_EXAMPLE_GLOBS: &str = "**/examples/**,**/example/**,**/_examples/**";

pub(super) const DEFAULT_SUPPORT_GLOBS: &str = "**/conftest.py,**/testutil/**,**/testutils/**,**/test_util/**,**/test_utils/**,**/test_helpers/**,**/test_support/**,**/testing/**,**/tests/common/**,**/tests/support/**,**/tests/shared/**,**/tests/helpers/**,**/test/common/**,**/test/support/**,**/test/shared/**,**/test/helpers/**,**/spec/support/**,**/__mocks__/**";

pub(super) const DEFAULT_ENTRY_GLOBS: &str = "**/src/main.rs,**/src/bin/**,**/build.rs,**/main.go,**/main.lgo,**/cmd/**,**/__main__.py,**/manage.py,**/scripts/**";

pub(super) const DEFAULT_DATA_GLOBS: &str =
    "**/testdata/**,**/test-data/**,**/__fixtures__/**,**/__snapshots__/**";
