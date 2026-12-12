<?php

// Runs every case in ../cases through genl/matice itself and writes ../fixtures/<group>.json with a
// provenance header. Each case gets its own Laravel application and its own directory tree, copied from
// ../lang/<tree>. A `*.php.json` file in a tree is written for PHP as the PHP array file `<name>.php`
// that returns the JSON's content; the Rust tests read the same file as the JSON group `<name>.json`.
//
// Nothing in the fixtures depends on the clock, randomness or absolute paths: the case directory is
// replaced by <base> in every output. A PHP error that no case expects fails the run.

declare(strict_types=1);

ini_set('serialize_precision', '-1');
ini_set('precision', '14');
date_default_timezone_set('UTC');
setlocale(LC_ALL, 'C');
putenv('COLUMNS=160');

require __DIR__ . '/vendor/autoload.php';

use Genl\Matice\Commands\TranslationsGeneratorCommand;
use Genl\Matice\MaticeServiceProvider;
use Illuminate\Support\Facades\{Blade, Lang};
use Orchestra\Testbench\Foundation\Application as TestbenchApplication;
use Symfony\Component\Console\Application as ConsoleApplication;
use Symfony\Component\Console\Input\ArrayInput;
use Symfony\Component\Console\Output\BufferedOutput;

const GROUPS = ['translations', 'generate', 'directive', 'command'];
const SKELETON = ['bootstrap/cache', 'config', 'resources/views', 'storage/app/public', 'storage/framework/cache/data',
    'storage/framework/sessions', 'storage/framework/testing', 'storage/framework/views', 'storage/logs'];

$root = dirname(__DIR__);
$casesDir = $root . '/cases';
$langDir = $root . '/lang';
$outDir = $root . '/fixtures';
$work = sys_get_temp_dir() . '/oxblade-matice-' . bin2hex(random_bytes(6));
@mkdir($outDir, 0o755, true);
@mkdir($work, 0o755, true);

$installed = json_decode((string) file_get_contents(__DIR__ . '/vendor/composer/installed.json'), true);
$versions = [];
foreach ($installed['packages'] ?? $installed as $package) {
    $versions[$package['name']] = $package['version'];
}
ksort($versions);
$provenance = [
    'generator' => 'conformance/php/generate.php',
    'php' => PHP_VERSION,
    'packages' => $versions,
    'ini' => ['precision' => ini_get('precision'), 'serialize_precision' => ini_get('serialize_precision')],
    'locale' => 'C',
    'timezone' => date_default_timezone_get(),
    'int_size' => PHP_INT_SIZE,
];

foreach (GROUPS as $group) {
    $cases = json_decode((string) file_get_contents("$casesDir/$group.json"), true, 512, JSON_THROW_ON_ERROR)['cases'];
    $ids = [];
    $out = [];
    foreach ($cases as $index => $case) {
        if (in_array($case['id'], $ids, true)) {
            throw new RuntimeException("duplicate case id {$case['id']} in $group.json");
        }
        $ids[] = $case['id'];
        $out[] = run_case($case, $group, sprintf('%s/%s-%04d', $work, $group, $index)) + ['id' => $case['id']];
    }
    $fixture = ['generated_by' => $provenance, 'group' => $group, 'cases' => $out];
    file_put_contents("$outDir/$group.json", json_encode($fixture, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n");
    echo count($out), " $group cases\n";
}

remove($work);

/** One case in its own application. Returns the fixture entry: an output, or the error PHP raised. */
function run_case(array $case, string $group, string $base): array
{
    try {
        prepare($case, $base);
        $app = application($case, $base);
        prepare_cache($case, $app);
        set_error_handler(static function (int $severity, string $message, string $file, int $line): bool {
            if (!(error_reporting() & $severity)) {
                return false; // an @-suppressed message is PHP's own to ignore
            }
            throw new ErrorException($message, 0, $severity, $file, $line);
        });
        try {
            $result = match ($group) {
                'translations' => json_encode($app->make('matice')->translations($case['locales'] ?? [], $case['options'] ?? [])),
                'generate' => $app->make('matice')->generate(
                    $case['locales'] ?? null,
                    $case['wrap_in_html'] ?? true,
                    $case['use_cache'] ?? false,
                    $case['has_export'] ?? true,
                    $case['options'] ?? [],
                ),
                'directive' => render($case, $app),
                'command' => command($case, $app),
            };
        } finally {
            restore_error_handler();
        }
        if ($group === 'translations') {
            $result = ['json' => $result === false ? null : $result]
                + ($result === false ? ['json_error' => json_last_error_msg()] : []);
        }
        if ($group === 'directive') {
            $result['file'] = generated_file($app);
        }
        $entry = ['kind' => 'output', 'out' => normalise($result, $base)];
    } catch (Throwable $error) {
        $entry = [
            'kind' => 'error',
            'class' => get_class($error),
            'message' => normalise($error->getMessage(), $base),
            'status' => method_exists($error, 'getStatusCode') ? $error->getStatusCode() : null,
        ];
        if ($group === 'command' && ($case['check_console_failure'] ?? false)) {
            // The console application catches the exception and reports the exit code and diagnostic.
            $console = new ConsoleApplication();
            $console->setAutoExit(false);
            $command = $app->make(TranslationsGeneratorCommand::class);
            $command->setLaravel($app);
            $console->addCommand($command);
            $output = new BufferedOutput();
            $status = $console->run(new ArrayInput(['command' => $command->getName()]), $output);
            $entry['console'] = normalise(['status' => $status, 'output' => $output->fetch()], $base);
        }
    }
    remove($base);
    if (file_exists($base)) {
        throw new RuntimeException("cannot remove $base");
    }
    return $entry;
}

/** The case's directory tree: a Laravel skeleton, the tree's files, and a lang path that is a file when asked. */
function prepare(array $case, string $base): void
{
    foreach (SKELETON as $dir) {
        if (! is_dir("$base/$dir") && ! @mkdir("$base/$dir", 0o755, true)) {
            throw new RuntimeException("cannot create $base/$dir");
        }
    }
    if (($case['lang_is_file'] ?? false) === true) {
        file_put_contents("$base/lang", "not a directory\n");
    }
    if (isset($case['tree'])) {
        copy_tree($GLOBALS['langDir'] . "/{$case['tree']}", $base, '');
    }
}

/** Copies one tree into the case directory. `x.php.json` becomes `x.php`, a PHP file returning the JSON. */
function copy_tree(string $source, string $base, string $prefix): void
{
    $entries = scandir($source) ?: [];
    foreach ($entries as $entry) {
        if ($entry === '.' || $entry === '..') {
            continue;
        }
        $path = "$source/$entry";
        $target = "$base/$prefix$entry";
        if (is_dir($path)) {
            if (! mkdir($target, 0o755) && ! is_dir($target)) {
                throw new RuntimeException("cannot create $target");
            }
            copy_tree($path, $base, "$prefix$entry/");
        } elseif (str_ends_with($entry, '.php.json')) {
            $value = json_decode((string) file_get_contents($path), true, 512, JSON_THROW_ON_ERROR);
            file_put_contents(substr($target, 0, -5), "<?php\n\nreturn " . var_export($value, true) . ";\n");
        } else {
            copy($path, $target);
        }
    }
}

/** Boots a Laravel application with genl/matice and the case's config, locale and environment. */
function application(array $case, string $base): \Illuminate\Foundation\Application
{
    $app = TestbenchApplication::create($base, null, [
        'extra' => ['providers' => [MaticeServiceProvider::class], 'dont-discover' => ['*']],
    ]);
    $app['env'] = $case['app']['env'] ?? 'local';
    $app->setLocale($case['app']['locale'] ?? 'en');
    config([
        'app.fallback_locale' => $case['app']['fallback_locale'] ?? 'en',
        'matice.lang_directory' => "$base/lang",
        'matice.use_generated_translations_file_in_prod' => true,
        'matice.generate_translations_path' => "$base/out/matice_translations.js",
        'matice.only' => [],
        'matice.except' => [],
    ]);
    foreach ($case['config'] ?? [] as $key => $value) {
        match ($key) {
            'json_paths' => array_map(static fn (string $path) => Lang::addJsonPath("$base/$path"), $value),
            'lang_directory' => config(['matice.lang_directory' => "$base/$value"]),
            'generate_translations_path' => config(['matice.generate_translations_path' => "$base/$value"]),
            default => config(["matice.$key" => $value]),
        };
    }
    return $app;
}

/** Puts the case's cached file in place: generated by `matice:generate`, given as content, or a directory. */
function prepare_cache(array $case, \Illuminate\Foundation\Application $app): string
{
    $path = config('matice.generate_translations_path');
    $cached = $case['cached'] ?? null;
    if ($cached === null) {
        return $path;
    }
    if (($cached['as_dir'] ?? false) === true) {
        if (! mkdir($path, 0o755, true) && ! is_dir($path)) {
            throw new RuntimeException("cannot create $path");
        }
    } elseif (($cached['generated'] ?? false) === true) {
        command(['no_export' => $cached['no_export'] ?? false] + $case, $app);
    } else {
        if (! is_dir(dirname($path)) && ! mkdir(dirname($path), 0o755, true)) {
            throw new RuntimeException("cannot create " . dirname($path));
        }
        file_put_contents($path, $cached['content']);
    }
    return $path;
}

/** `@translations` rendered once per request from a real view file, as real pages are. */
function render(array $case, \Illuminate\Foundation\Application $app): array
{
    $html = [];
    if (($case['compile_only'] ?? false) === true) {
        Blade::compileString($case['template']);
        return ['html' => $html];
    }
    foreach ($case['requests'] ?? [[]] as $index => $request) {
        $name = "probe$index";
        $app->make('view')->addNamespace('probe', $app->resourcePath('views'));
        file_put_contents($app->resourcePath("views/$name.blade.php"), $request['template'] ?? $case['template']);
        if (array_key_exists('locale', $request)) {
            $app->setLocale($request['locale']);
        }
        $html[] = view("probe::$name", $case['data'] ?? [])->render();
    }
    return ['html' => $html];
}

/** `matice:generate`, run as Artisan runs it; the command's exceptions reach the fixture. */
function command(array $case, \Illuminate\Foundation\Application $app): array
{
    $command = $app->make(TranslationsGeneratorCommand::class);
    $command->setLaravel($app);
    $output = new BufferedOutput();
    $status = $command->run(new ArrayInput(($case['no_export'] ?? false) ? ['--no-export' => true] : []), $output);
    $result = ['status' => $status, 'output' => $output->fetch()];
    if ($status === 0) {
        $result['file'] = file_get_contents(config('matice.generate_translations_path'));
    }
    return $result;
}

/** The generated file's content after the case, or null when the case did not produce one. */
function generated_file(\Illuminate\Foundation\Application $app): ?string
{
    $path = config('matice.generate_translations_path');
    return is_file($path) ? file_get_contents($path) : null;
}

function normalise(mixed $value, string $base): mixed
{
    if (is_array($value)) {
        return array_map(static fn ($item) => normalise($item, $base), $value);
    }
    return is_string($value) && $base !== '' ? str_replace($base, '<base>', $value) : $value;
}

function remove(string $path): void
{
    if (is_dir($path) && ! is_link($path)) {
        foreach (scandir($path) ?: [] as $entry) {
            if ($entry !== '.' && $entry !== '..') {
                remove("$path/$entry");
            }
        }
        rmdir($path);
    } elseif (file_exists($path) || is_link($path)) {
        unlink($path);
    }
}
