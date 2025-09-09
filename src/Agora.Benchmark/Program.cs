using BenchmarkDotNet.Running;

namespace Agora.Benchmark;

internal class Program
{
    static void Main(string[] args)
    {
        //BenchmarkRunner.Run<JsonSerializerBenchmarks>();
        BenchmarkRunner.Run<FuzzBenchmark>();
    }
}