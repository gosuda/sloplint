require "nokogiri"
require "faraday"
require "sidekiq"
require "redis"
require "pg"
require "sequel"
require "dry/monads"
require "httpx"
require "oj"
require "thor"
require "zeitwerk"
require "puma"
require "rack"
require "aws-sdk-s3"

require "rack/utils"
require "rack.rb"
require "json"
require "set"
require "time"
require "securerandom"
require "fileutils"
require "open3"
require "digest/sha2"
require "uri"
require "net/http"
require "io/console"
require "tempfile"
require_relative "store"
require "./queue"
require "../clock"
require "/opt/workers/retry"
require "plugins/#{driver}"
require adapter
Loader.require "codec"

def prepare_transport
  require "net/ssh"
end

def require(feature)
  registry.fetch(feature)
end

require "archive"

def Kernel.require(feature)
  registry.fetch(feature)
end

Kernel.require "vault"
