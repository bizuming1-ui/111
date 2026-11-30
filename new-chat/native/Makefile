# 构建原生扩展：make -C native  （产物放到 agent/ 供 Python 加载）
#   Linux / macOS：libframediff.so libqos.so libinputsim.so（inputsim 在非 Windows 上只是占位桩）
#   Windows (MSYS2 / MinGW)：framediff.dll qos.dll inputsim.dll
CC ?= gcc
CXX ?= g++
OUT := ../agent

ifeq ($(OS),Windows_NT)
  EXT := dll
  PRE :=
  WINLIBS := -luser32
  PIC :=
else
  EXT := so
  PRE := lib
  WINLIBS :=
  PIC := -fPIC
endif

all: $(OUT)/$(PRE)framediff.$(EXT) $(OUT)/$(PRE)qos.$(EXT) $(OUT)/$(PRE)inputsim.$(EXT)

$(OUT)/$(PRE)framediff.$(EXT): framediff.c
	$(CC) -O3 -std=c99 -Wall -Wextra -shared $(PIC) -o $@ $<

$(OUT)/$(PRE)qos.$(EXT): qos.cpp
	$(CXX) -O2 -std=c++17 -Wall -Wextra -shared $(PIC) -o $@ $< $(if $(WINLIBS),-static-libgcc -static-libstdc++)

$(OUT)/$(PRE)inputsim.$(EXT): inputsim.c
	$(CC) -O2 -std=c11 -Wall -Wextra -shared $(PIC) -o $@ $< $(WINLIBS)

clean:
	rm -f $(OUT)/*framediff.$(EXT) $(OUT)/*qos.$(EXT) $(OUT)/*inputsim.$(EXT)
