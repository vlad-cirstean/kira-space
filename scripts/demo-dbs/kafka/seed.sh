#!/usr/bin/env bash
# `orders`, `empty-topic` and the consumer group mirror testsupport/kafka.go; `large-topic` is
# demo-only, at the ~20k scale of the relational seeds.
set -euo pipefail

BROKER=localhost:9092

kafka-topics --bootstrap-server "$BROKER" --create --if-not-exists \
  --topic orders --partitions 2 --replication-factor 1
kafka-topics --bootstrap-server "$BROKER" --create --if-not-exists \
  --topic empty-topic --partitions 1 --replication-factor 1
kafka-topics --bootstrap-server "$BROKER" --create --if-not-exists \
  --topic large-topic --partitions 4 --replication-factor 1

for i in $(seq 0 14); do
  echo "key-${i}:{\"seq\":${i}}"
done | kafka-console-producer --broker-list "$BROKER" --topic orders \
  --property "parse.key=true" --property "key.separator=:"

# Same ~20k scale as the relational seeds' `orders` table, so the topic view exercises pagination
# and large counts.
seq 0 19999 | awk '{ printf "key-%d:{\"seq\":%d}\n", $1, $1 }' | \
  kafka-console-producer --broker-list "$BROKER" --topic large-topic \
    --property "parse.key=true" --property "key.separator=:"

# Registers kira-demo-group in the topics/consumer-groups tree — a group only appears there once
# some consumer has joined it and consumed at least one message.
kafka-console-consumer --bootstrap-server "$BROKER" --topic orders --group kira-demo-group \
  --from-beginning --max-messages 15 --timeout-ms 10000 >/dev/null 2>&1 || true
