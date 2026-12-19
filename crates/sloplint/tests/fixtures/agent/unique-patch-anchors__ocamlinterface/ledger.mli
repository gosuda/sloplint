val export_csv :
  account:string ->
  start_time:int ->
  end_time:int ->
  currency:string ->
  include_pending:bool ->
  (string, string) result

val export_json :
  account:string ->
  start_time:int ->
  end_time:int ->
  currency:string ->
  include_pending:bool ->
  (string, string) result

val export_xml :
  account:string ->
  start_time:int ->
  end_time:int ->
  currency:string ->
  include_pending:bool ->
  (string, string) result
