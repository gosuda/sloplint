<?php
function greet($name, $loud) {
    return render_greeting($name, $loud);
}
function render_greeting($name, $loud) {
    return $name;
}
class Postal { public static function send($letter) { return deliver($letter); } }
class Courier { public static function send($letter) { return deliver($letter); } }
$handler = Postal::send(...);
