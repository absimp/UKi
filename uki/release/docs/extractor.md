# UKi Pack Maker: build the art pack

UKi draws with Kisekae's art, which is not part of any UKi download. This builds the art pack, `kkl.ukpack`, on
your own machine from Kisekae Local (KKL) 108.1.

**Easiest:** double-click `make-pack.bat`. It downloads KKL 108.1 from the SPNATI repository
(https://gitgud.io/spnati/spnati, `tools/kkl/kkl-108.1.zip`, 44 MB), unpacks it into `kkl-108.1\` here and writes
`kkl.ukpack` next to this file, in about a minute. You can delete `kkl-108.1\` afterwards (or keep it: the next run
reuses it).

**Your own KKL 108.1** (the folder with `kkl.exe`):
```
make-pack.bat "C:\path\to\kkl"
```
or by hand:
```
uki-convert.exe "C:\path\to\kkl" data\recipe.json kkl.ukpack
```

The extractor first checks that the folder really is KKL 108.1 (the art files must be the ones this data was made
for) and stops with a message if it is not: plain Kisekae 174, another KKL version or a modded install would give a
broken pack. The `data` folder holds what UKi learned about how Kisekae puts a character together (piece lists,
colour bindings, rules); the art itself is read from KKL.

Then: copy `kkl.ukpack` into your game (UKi's README, "Use the pack in your game"), or into a Mall Day demo (its
README says where). The pack comes gzipped (about 5 MB); every UKi library reads it as is. (A plain, unzipped pack, about 86 MB: set `UKI_PLAIN_PACK=1` before running.)
