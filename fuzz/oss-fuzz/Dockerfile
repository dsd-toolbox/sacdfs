FROM gcr.io/oss-fuzz-base/base-builder-rust
RUN git clone --depth 1 https://github.com/dsd-toolbox/sacdfs.git "$SRC/sacdfs"
WORKDIR $SRC/sacdfs
COPY build.sh $SRC/
