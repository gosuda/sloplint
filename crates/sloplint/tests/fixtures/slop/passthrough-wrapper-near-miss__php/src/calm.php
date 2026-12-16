<?php
function greet($name, $loud) {
    return render_greeting($loud, $name);
}
function render_greeting($first, $second) {
    return $first;
}
class Postal { public function send($letter) { return deliver($letter); } public function handler() { return $this->send(...); } }
