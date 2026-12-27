# Image du playground. Contexte de construction : la racine du dépôt
# (cf. docker-compose.yml).
FROM rust:1-slim-trixie AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p urban-json-playground

FROM debian:trixie-slim
RUN useradd --system --uid 10001 --no-create-home playground
COPY --from=build /src/target/release/urban-json-playground /usr/local/bin/
USER playground
ENV PLAYGROUND_ADDR=0.0.0.0:8000
EXPOSE 8000
HEALTHCHECK --interval=15s --timeout=3s --start-period=10s --retries=3 \
    CMD ["urban-json-playground", "--healthcheck"]
CMD ["urban-json-playground"]
