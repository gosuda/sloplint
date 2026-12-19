<?php

declare(strict_types=1);

namespace App;

final class Clock
{
    public static function backoff(): void
    {
        sleep(5);
        usleep(500);
    }
}
