<?php

function load(array $entries, string $key): string
{
    return $entries[$key];
}

function notImplemented(string $what): RuntimeException
{
    return new RuntimeException($what . ' is not implemented');
}

function remove(string $key): void
{
    throw new RuntimeException('cannot remove ' . $key);
}
