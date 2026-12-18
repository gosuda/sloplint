let tick () = (1 [@attr Thread.delay 1.0])
let pause () = () [@@attr Unix.sleep 1]
[@@@attr Unix.sleepf 0.5]
