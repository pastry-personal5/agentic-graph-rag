import Foundation
import Vision
import Darwin

struct Photo: Decodable {
    let path: String
    let id: String
}

struct Result: Encodable {
    let revision: Int
    let dimensions: Int
    let elementType: String
    let firstMilliseconds: Double
    let latencyMilliseconds: [Double]
    let throughput: Double
    let passes: Int
    let repeatDistance: Float
    let peakResidentBytes: Int64
    let vectors: [[Float]]
    let distances: [[Float]]
}

func encodePhoto(_ url: URL) throws -> VNFeaturePrintObservation {
    let request = VNGenerateImageFeaturePrintRequest()
    request.revision = VNGenerateImageFeaturePrintRequestRevision2
    try VNImageRequestHandler(url: url, options: [:]).perform([request])
    guard let feature = request.results?.first else {
        throw CocoaError(.fileReadCorruptFile)
    }
    return feature
}

func milliseconds(_ start: UInt64) -> Double {
    Double(DispatchTime.now().uptimeNanoseconds - start) / 1_000_000
}

guard CommandLine.arguments.count >= 2 else {
    throw CocoaError(.fileNoSuchFile)
}
let root = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let passes = CommandLine.arguments.count > 2 ? (Int(CommandLine.arguments[2]) ?? 1) : 1
precondition(passes > 0)
let photos = try JSONDecoder().decode([Photo].self, from: Data(contentsOf: root.appendingPathComponent("manifest.json")))
let urls = photos.map { root.appendingPathComponent($0.path) }
let firstStart = DispatchTime.now().uptimeNanoseconds
let initial = try encodePhoto(urls[0])
let firstMilliseconds = milliseconds(firstStart)
for url in urls.prefix(5) { _ = try encodePhoto(url) }
var observations: [VNFeaturePrintObservation] = []
var latency: [Double] = []
let start = DispatchTime.now().uptimeNanoseconds
for pass in 0..<passes {
    for url in urls {
        let itemStart = DispatchTime.now().uptimeNanoseconds
        let observation = try autoreleasepool { try encodePhoto(url) }
        if pass == 0 { observations.append(observation) }
        latency.append(milliseconds(itemStart))
    }
}
let throughput = Double(latency.count) / (milliseconds(start) / 1_000)
var repeatDistance: Float = 0
try initial.computeDistance(&repeatDistance, to: observations[0])
let vectors = observations.map { observation in
    precondition(observation.elementType == .float)
    return observation.data.withUnsafeBytes { Array($0.bindMemory(to: Float.self)) }
}
var distances = Array(repeating: Array(repeating: Float.zero, count: photos.count), count: photos.count)
for i in observations.indices {
    for j in (i + 1)..<observations.count {
        var distance: Float = 0
        try observations[i].computeDistance(&distance, to: observations[j])
        distances[i][j] = distance
        distances[j][i] = distance
    }
}
var usage = rusage()
getrusage(RUSAGE_SELF, &usage)
let result = Result(revision: VNGenerateImageFeaturePrintRequestRevision2, dimensions: initial.elementCount,
                    elementType: String(describing: initial.elementType), firstMilliseconds: firstMilliseconds,
                    latencyMilliseconds: latency, throughput: throughput, passes: passes, repeatDistance: repeatDistance,
                    peakResidentBytes: Int64(usage.ru_maxrss),
                    vectors: vectors, distances: distances)
let output = root.appendingPathComponent("results/vision.json")
try JSONEncoder().encode(result).write(to: output)
print("Vision revision 2: \(result.dimensions) dimensions, \(result.throughput) photos/s, first \(firstMilliseconds) ms")
