<?php

function load(string $key): string
{
    throw new RuntimeException('Not implemented');
}

function save(string $key, string $value): void
{
    // TODO: write to disk
    throw new LogicException('save is not implemented yet');
}
