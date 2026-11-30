# 构建原生扩展：make -C native  （产物放到 agent/ 供 Python 加载）
CC ?= gcc
CXX ?= g++
OUT := ../agent

all: $(OUT)/libframediff.so $(OUT)/libqos.so

$(OUT)/libframediff.so: framediff.c
	$(CC) -O3 -std=c99 -Wall -Wextra -shared -fPIC -o $@ $<

$(OUT)/libqos.so: qos.cpp
	$(CXX) -O2 -std=c++17 -Wall -Wextra -shared -fPIC -o $@ $<

clean:
	rm -f $(OUT)/libframediff.so $(OUT)/libqos.so
