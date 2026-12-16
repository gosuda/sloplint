<?php

declare(strict_types=1);

namespace App\Tests;

use PHPUnit\Framework\TestCase;

final class ClockTest extends TestCase
{
    public function testZeroSleepsStaySilent(): void
    {
        sleep(0);
        usleep(+0);
        time_nanosleep(0, 0);
        sleep(-1);
    }

    public function testLookalikesStaySilent(): void
    {
        $this->pause(2);
        Timers\sleep(2);
    }
}
