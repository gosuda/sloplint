pub mod shell;
const _: () = assert!(shell::front::Public::ID == if cfg!(expect_direct) { 9 } else { 7 });
