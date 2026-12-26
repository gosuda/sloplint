<?php

function connect(string $host, string $port, string $user, string $password, string $database, string $schema, string $timezone, string $region): string
{
    return implode(' ', [$host, $port, $user, $password, $database, $schema, $timezone, $region]);
}
