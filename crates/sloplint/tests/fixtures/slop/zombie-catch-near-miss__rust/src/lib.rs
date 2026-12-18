enum LoadError {
    NotFound,
    Corrupt,
}

fn load() -> Result<u32, LoadError> {
    Ok(1)
}

fn fallible() -> Result<u32, &'static str> {
    Ok(1)
}

fn flush() -> Result<(), &'static str> {
    Ok(())
}

fn rollback() {}

fn record_failure(_err: &str) {}

fn is_benign(err: &str) -> bool {
    err.is_empty()
}

pub fn log_without_rethrow() {
    match fallible() {
        Ok(_) => {}
        Err(err) => {
            tracing::error!("stopping propagation: {err}");
        }
    }
}

pub fn bare_rethrow_without_log() -> Result<u32, &'static str> {
    match fallible() {
        Ok(value) => Ok(value),
        Err(err) => Err(err),
    }
}

pub fn log_and_wrap_error() -> Result<u32, String> {
    match fallible() {
        Ok(value) => Ok(value),
        Err(err) => {
            tracing::error!("converting error: {err}");
            return Err(format!("context: {err}"));
        }
    }
}

pub fn fallback_on_error() -> u32 {
    match fallible() {
        Ok(value) => value,
        Err(_) => 0,
    }
}

pub fn handled_error() {
    match fallible() {
        Ok(_) => {}
        Err(err) => record_failure(err),
    }
}

pub fn log_rollback_and_rethrow() -> Result<u32, &'static str> {
    match fallible() {
        Ok(value) => Ok(value),
        Err(err) => {
            tracing::error!("rolling back: {err}");
            rollback();
            return Err(err);
        }
    }
}

pub fn guarded_err_arm() {
    match fallible() {
        Ok(_) => {}
        Err(err) if is_benign(err) => {}
        Err(err) => record_failure(err),
    }
}

pub fn specific_error_variant_ignored() {
    match load() {
        Ok(_) => {}
        Err(LoadError::NotFound) => {}
        Err(LoadError::Corrupt) => record_failure("corrupt"),
    }
}

pub fn if_let_with_else_branch() {
    if let Err(_) = flush() {
    } else {
        rollback();
    }
}

pub fn if_let_early_return() {
    if let Err(_) = flush() {
        return;
    }
    rollback();
}

pub struct Handle;

impl Drop for Handle {
    fn drop(&mut self) {
        if let Err(_) = flush() {}
    }
}

impl Handle {
    pub fn close(&mut self) {
        match flush() {
            Ok(()) => {}
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::flush;

    #[test]
    fn test_role_shifts_info_off() {
        if let Err(_) = flush() {}
    }
}
