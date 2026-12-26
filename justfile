set shell := ["cargo", "run", "--quiet", "--manifest-path", "xtask/Cargo.toml", "--"]

tokens:
  tokens

dev:
  dev

build:
  build

test:
  test

doctor:
  doctor

reset-db:
  reset-db

reindex:
  reindex

gen-types:
  gen-types

universe *args="":
  universe {{args}}

eval *args="":
  eval {{args}}

doc-gallery:
  doc-gallery

measure-voice:
  measure-voice

sample-data:
  sample-data

saudi-verify:
  saudi-verify

saudi-record:
  saudi-record

discover-archive host:
  discover-archive {{host}}
