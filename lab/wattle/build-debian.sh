set -eu
cd "${SERVER_WORKDIR:?Set SERVER_WORKDIR}"; export PATH=/usr/local/cuda-12.9/bin:$PWD/deps/usr/bin:$PATH LD_LIBRARY_PATH=$PWD/deps/usr/lib/x86_64-linux-gnu:/usr/local/cuda-12.9/lib64
export NVCC_PREPEND_FLAGS="-I$PWD/cuda129-compat"
nvcc -V; test "$(git -C llama.cpp rev-parse HEAD)" = b73db588ec6e54fec6a08850c596d951e0731901
cmake -DCMAKE_CUDA_FLAGS="-I$PWD/cuda129-compat" -S llama.cpp -B cuda61 -DCMAKE_BUILD_TYPE=Release -DGGML_CUDA=ON -DCMAKE_CUDA_ARCHITECTURES=61 -DGGML_CUDA_FA=OFF -DLLAMA_BUILD_MTMD=OFF -DLLAMA_BUILD_UI=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DLLAMA_BUILD_SERVER=ON -DLLAMA_OPENSSL=ON -DGGML_NATIVE=ON >cuda61-config2.log 2>&1 || { tail -15 cuda61-config2.log;exit 1; }
cmake --build cuda61 -j 5 --target llama-server >cuda61-build.log 2>&1 || { tail -20 cuda61-build.log;exit 1; }
cuda61/bin/llama-server --list-devices 2>&1 |tail -6
