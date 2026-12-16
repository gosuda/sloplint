<?php

declare(strict_types=1);

namespace App\Tests;

use PHPUnit\Framework\TestCase;
use function Vendor\FakeClock\sleep as snooze, Vendor\FakeClock\wait as USleep;
use Vendor\Timers\{function tick as time_nanosleep, time_sleep_until};

final class AliasTest extends TestCase
{
    public function testOnlyBoundFunctionNamesHideGlobalSleeps(): void
    {
        sleep(2);
        usleep(500);
        \usleep(500);
        time_nanosleep(0, 1);
        time_sleep_until(microtime(true) + 5);
    }
}
