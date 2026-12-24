pub fn connect(host: &str, port: &str, user: &str, password: &str, database: &str, schema: &str, timezone: &str) -> usize {
    host.len() + port.len() + user.len() + password.len() + database.len() + schema.len() + timezone.len()
}

pub fn open_session((host, port, user, password, database, schema, timezone, region): (u8, u8, u8, u8, u8, u8, u8, u8), retries: u8) -> u8 {
    host + port + user + password + database + schema + timezone + region + retries
}

pub struct Remote;

impl Connector for Remote {
    fn connect(&self, host: &str, port: &str, user: &str, password: &str, database: &str, schema: &str, timezone: &str, region: &str) -> usize {
        host.len() + port.len() + user.len() + password.len() + database.len() + schema.len() + timezone.len() + region.len()
    }
}
