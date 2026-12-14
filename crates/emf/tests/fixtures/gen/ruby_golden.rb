#!/usr/bin/env ruby
# frozen_string_literal: true

# Run from any directory. See ../README.md for provenance and deviations.
require 'fileutils'

ENV['EMF_BACKEND'] = 'ruby'
gem 'emf', '0.2.1'
require 'emf'

abort 'expected the Ruby backend' unless Emf::Backend.resolved == :ruby

root = File.expand_path('..', __dir__)
fixtures = Dir.glob('{emf/valid/*.emf,wmf/valid/*.wmf}', base: root).sort
fixtures.concat(%w[
                  synth/minimal.emf
                  synth/emfplus-dual.emf
                  synth/placeable-polygon.wmf
                  synth/standard-polygon.wmf
                  synth/placeable-bad-checksum.wmf
                ])

failures = []
fixtures.each do |relative|
  bytes = File.binread(File.join(root, relative))
  begin
    golden = Emf::Backend.serialize(Emf::Backend.parse(bytes))
  rescue Emf::FormatError, Emf::ParseError, Emf::SerializeError => e
    failures << "#{relative}: #{e.class}: #{e.message}"
    next
  end

  output = File.join(root, 'golden', "#{relative}.ruby.bin")
  FileUtils.mkdir_p(File.dirname(output))
  File.binwrite(output, golden)
  puts "#{relative}.ruby.bin: #{golden.bytesize} bytes"
end

abort failures.join("\n") unless failures.empty?
