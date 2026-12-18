<?php
function check_ready($ready) {
    assert($ready);
}

function check_queue($hasCapacity, $hasWorkers) {
    assert($hasCapacity, '');
    assert($hasWorkers, 'The queue needs at least one worker to process jobs');
}
