<?php

declare(strict_types=1);

namespace App\Tests;

use PHPUnit\Framework\TestCase;

final class ClockTest extends TestCase
{
    public function testWaitsForTheClock(): void
    {
        sleep(2);
    }

    public function testWaitsInMicroseconds(): void
    {
        \usleep(500);
    }

    public function testNanosleepsPastTheTick(): void
    {
        time_nanosleep(0, 250_000_000);
    }

    public function testSleepsUntilTheDeadline(): void
    {
        time_sleep_until(microtime(true) + 5);
    }
}
