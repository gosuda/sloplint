fn fallible() -> Result<u32, &'static str> {
    Ok(1)
}

fn work() -> Result<(), &'static str> {
    Ok(())
}

fn ok_branch() {}

fn handle(_err: &str) {}

pub fn empty_match_block() {
    match work() {
        Ok(()) => ok_branch(),
        Err(_) => {}
    }
}

pub fn unit_match_arm() {
    match work() {
        Ok(()) => ok_branch(),
        Err(_) => (),
    }
}

pub fn comment_only_match_block() {
    match work() {
        Ok(()) => ok_branch(),
        Err(_err) => {
            // intentionally ignored without handling
        }
    }
}

pub fn log_and_tail_rethrow() -> Result<u32, &'static str> {
    match fallible() {
        Ok(value) => Ok(value),
        Err(err) => {
            error!("request failed: {err}");
            Err(err)
        }
    }
}

pub fn qualified_log_and_return_rethrow() -> Result<u32, &'static str> {
    match fallible() {
        Ok(value) => Ok(value),
        Result::Err(err) => {
            tracing::error!("request failed: {err}");
            return Result::Err(err);
        }
    }
}

pub fn if_let_empty_swallow() {
    if let Err(_) = work() {}
}

pub fn if_let_log_and_rethrow() -> Result<(), &'static str> {
    if let Err(err) = work() {
        log::warn!("work failed: {err}");
        return Err(err);
    }
    Ok(())
}

pub fn control_handled_and_wrapped() -> Result<u32, String> {
    if let Err(err) = work() {
        handle(err);
    }
    match fallible() {
        Ok(value) => Ok(value),
        Err(err) => {
            tracing::error!("wrapping failure: {err}");
            Err(format!("wrapped: {err}"))
        }
    }
}
