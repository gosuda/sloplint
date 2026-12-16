<?php

declare(strict_types=1);

namespace App\TestUtils;

final class Clock
{
    public static function pause(): void
    {
        usleep(250);
    }
}
