datatype Result<T> = Success(value: T) | Failure(error: string)
{
  predicate IsFailure() {
    Failure?
  }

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

method LoadOrZero(s: string) returns (n: int)
{
  n := 0;
  var r := ParseDigit(s);
  match r {
    case Success(v) => n := v;
    case Failure(_) =>
  }
}

module Dispatch {
  datatype Outcome = Done | Fail(reason: string)
  {
    predicate IsFailure() { this.Fail? }
    function PropagateFailure(): Outcome { this }
  }

  method Report(status: Outcome) {
    match status {
      case Done => print "ok";
      case Fail(_) => { }
    }
  }
}
