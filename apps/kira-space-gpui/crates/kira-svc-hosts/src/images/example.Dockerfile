# Extend Kira's default host image with your own tools. Build it, then pick it as a custom image
# for a host. Never put credentials in a Dockerfile.
FROM kira-dev:@TAG@
# RUN apt-get update && apt-get install -y --no-install-recommends <package> && rm -rf /var/lib/apt/lists/*
