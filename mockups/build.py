"""Inline src/shared.js into each page in src/ so every page works as one file."""
import pathlib
here = pathlib.Path(__file__).parent
js = (here / 'src/shared.js').read_text()
for page in (here / 'src').glob('*.html'):
    (here / page.name).write_text(page.read_text().replace('<!--SHARED-->', '<script>\n' + js + '\n</script>'))
    print('built', page.name)
