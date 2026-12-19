<?php

declare(strict_types=1);

namespace App\Tests;

use PHPUnit\Framework\TestCase;

function sleep(int $seconds): int
{
    return $seconds;
}

final class ShadowTest extends TestCase
{
    public function testLocalSleepStaysSilent(): void
    {
        sleep(2);
    }
}
