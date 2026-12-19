datatype Result<T> = Success(value: T) | Failure(error: string)
{
  predicate IsFailure() { Failure? }

  function PropagateFailure<U>(): Result<U>
    requires IsFailure()
  {
    Failure(error)
  }

  function Extract(): T
    requires !IsFailure()
  {
    value
  }
}

method ParseDigit(s: string) returns (r: Result<int>)
{
  if |s| == 1 && '0' <= s[0] <= '9' {
    return Success(s[0] as int - '0' as int);
  }
  return Failure("not a digit");
}

method LoadStrict(s: string) returns (r: Result<int>)
{
  var n :- ParseDigit(s);
  return Success(n + 1);
}

method LoadChecked(s: string) returns (n: int)
{
  var r := ParseDigit(s);
  match r {
    case Success(v) => n := v;
    case Failure(e) => n := -1;
  }
}

module Events {
  datatype Event = Failure(code: int) | Pending

  method Observe(event: Event) {
    match event {
      case Failure(_) =>
      case Pending => print "waiting";
    }
  }
}

module Delivery {
  datatype Status = Failure(attempt: int) | Aborted
  {
    predicate IsFailure() { Aborted? }
    function PropagateFailure(): Status { Aborted }
  }

  method Record(status: Status) {
    match status {
      case Failure(_) =>
      case Aborted => print "aborted";
    }
  }
}

module Audit {
  datatype Status = Ok | Failure(code: int)
  {
    predicate IsFailure() { Failure? }
    function PropagateFailure(retry: bool): Status { if retry then Ok else this }
  }

  method Trace(status: Status) {
    match status {
      case Ok => print "ok";
      case Failure(_) =>
    }
  }
}
