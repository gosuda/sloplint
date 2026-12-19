<?php

declare(strict_types=1);

namespace App\Tests;

use PHPUnit\Framework\TestCase;
use function Hardware\sleep;
use function Hardware\wait as usleep;
use function Hardware\{tick as time_nanosleep, pauseUntil as time_sleep_until};

final class ImportTest extends TestCase
{
    public function testImportedSleepStaysSilent(): void
    {
        sleep(2);
        usleep(500);
        time_nanosleep(0, 1);
        time_sleep_until(microtime(true) + 5);
    }
}
