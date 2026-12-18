require "nokogiri"
require('faraday')
require "sidekiq"
require "redis"
require "pg"
require "sequel"
require "dry/monads"
require "httpx"
require %q(oj)
self.require "thor"
require "zeitwerk"
require "puma"
require "rack"
Kernel.require("net/http/persistent")
::Kernel.require "aws-sdk-s3"
