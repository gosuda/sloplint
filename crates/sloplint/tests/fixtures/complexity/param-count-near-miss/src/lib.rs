pub fn connect(host: &str, port: &str, user: &str, password: &str, database: &str, schema: &str, timezone: &str) -> usize {
    host.len() + port.len() + user.len() + password.len() + database.len() + schema.len() + timezone.len()
}

pub struct Remote;

impl Connector for Remote {
    fn connect(&self, host: &str, port: &str, user: &str, password: &str, database: &str, schema: &str, timezone: &str, region: &str) -> usize {
        host.len() + port.len() + user.len() + password.len() + database.len() + schema.len() + timezone.len() + region.len()
    }
}
