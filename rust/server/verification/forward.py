"""Forward Rust Anything requests verbatim to the running original's loopback HTTP socket."""
import asyncio
import os
import sys


async def relay(reader, writer):
    try:
        remote, target = await asyncio.open_connection("127.0.0.1", int(os.environ["EASYDICT_ORIGINAL_HTTP_PORT"]))
    except OSError:
        writer.close()
        return
    async def pipe(src, dst):
        while data := await src.read(65536):
            dst.write(data)
            await dst.drain()
        if dst.can_write_eof():
            dst.write_eof()
    try:
        await asyncio.gather(pipe(reader, target), pipe(remote, writer))
    finally:
        writer.close()
        target.close()

async def main():
    server = await asyncio.start_server(relay, "127.0.0.1", int(sys.argv[1]))
    async with server:
        await server.serve_forever()
asyncio.run(main())
