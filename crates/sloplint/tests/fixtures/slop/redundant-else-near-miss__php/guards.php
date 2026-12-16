<?php

declare(strict_types=1);

function conditionalExit(bool $stop, bool $ready): void
{
    if ($stop) {
        if ($ready) {
            return;
        }
    } else {
        proceed();
    }
}

function decisionChain(int $value): void
{
    if ($value < 0) {
        return;
    } elseif ($value === 0) {
        return;
    } else {
        consume($value);
    }
}

function namedCall(bool $stop): void
{
    if ($stop) {
        fatal('recoverable');
    } else {
        proceed();
    }
}

function nestedFunction(bool $stop): void
{
    if ($stop) {
        $deferred = function (): void {
            return;
        };
    } else {
        proceed();
    }
}

function emptyElse(bool $stop): void
{
    if ($stop) {
        return;
    } else {
    }
}

function noElse(bool $stop): void
{
    if ($stop) {
        return;
    }
    proceed();
}

function nestedThrow(bool $stop): void
{
    if ($stop) {
        try {
            boom();
        } catch (\RuntimeException $e) {
            throw $e;
        }
    } else {
        proceed();
    }
}

function colonChain(int $value): void
{
    if ($value < 0):
        return;
    elseif ($value === 0):
        return;
    else:
        consume($value);
    endif;
}
