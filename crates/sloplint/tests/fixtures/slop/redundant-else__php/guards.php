<?php

declare(strict_types=1);

function returnEarly(bool $stop): void
{
    if ($stop) {
        return;
    } else {
        proceed();
    }
}

function throwEarly(bool $stop): void
{
    if ($stop) {
        throw new \InvalidArgumentException('invalid state');
    } else {
        proceed();
    }
}

function exitEarly(bool $stop): void
{
    if ($stop) {
        exit(1);
    } else {
        proceed();
    }
}

function dieEarly(bool $stop): void
{
    if ($stop) {
        die('boom');
    } else {
        proceed();
    }
}

function breakEarly(array $values): void
{
    foreach ($values as $value) {
        if ($value === 0) {
            break;
        } else {
            consume($value);
        }
    }
}

function continueEarly(array $values): void
{
    foreach ($values as $value) {
        if ($value < 0) {
            continue;
        } else {
            consume($value);
        }
    }
}

function gotoEarly(bool $stop): void
{
    if ($stop) {
        goto done;
    } else {
        proceed();
    }
    done:
}

function colonEarly(bool $stop): void
{
    if ($stop):
        return;
    else:
        proceed();
    endif;
}
