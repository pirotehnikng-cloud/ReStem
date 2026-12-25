pub struct CityEntry {
    pub lat: f32,
    pub lon: f32,
    pub city: &'static str,
    pub country: &'static str,
}

const CITIES: &[CityEntry] = &[
    // Russia & CIS
    CityEntry { lat: 55.7558, lon: 37.6173, city: "Moscow", country: "RU" },
    CityEntry { lat: 59.9343, lon: 30.3351, city: "Saint_Petersburg", country: "RU" },
    CityEntry { lat: 55.0084, lon: 82.9357, city: "Novosibirsk", country: "RU" },
    CityEntry { lat: 56.8389, lon: 60.6057, city: "Yekaterinburg", country: "RU" },
    CityEntry { lat: 55.7961, lon: 49.1064, city: "Kazan", country: "RU" },
    CityEntry { lat: 56.3269, lon: 44.0059, city: "Nizhny_Novgorod", country: "RU" },
    CityEntry { lat: 55.1644, lon: 61.4368, city: "Chelyabinsk", country: "RU" },
    CityEntry { lat: 53.1959, lon: 50.1002, city: "Samara", country: "RU" },
    CityEntry { lat: 54.9885, lon: 73.3242, city: "Omsk", country: "RU" },
    CityEntry { lat: 47.2357, lon: 39.7015, city: "Rostov-on-Don", country: "RU" },
    CityEntry { lat: 54.7388, lon: 55.9721, city: "Ufa", country: "RU" },
    CityEntry { lat: 56.0153, lon: 92.8932, city: "Krasnoyarsk", country: "RU" },
    CityEntry { lat: 51.6720, lon: 39.1843, city: "Voronezh", country: "RU" },
    CityEntry { lat: 58.0105, lon: 56.2502, city: "Perm", country: "RU" },
    CityEntry { lat: 48.7080, lon: 44.5133, city: "Volgograd", country: "RU" },
    CityEntry { lat: 45.0355, lon: 38.9753, city: "Krasnodar", country: "RU" },
    CityEntry { lat: 43.5855, lon: 39.7231, city: "Sochi", country: "RU" },
    CityEntry { lat: 51.5336, lon: 46.0343, city: "Saratov", country: "RU" },
    CityEntry { lat: 57.1522, lon: 65.5272, city: "Tyumen", country: "RU" },
    CityEntry { lat: 53.5079, lon: 49.4204, city: "Tolyatti", country: "RU" },
    CityEntry { lat: 56.8498, lon: 53.2045, city: "Izhevsk", country: "RU" },
    CityEntry { lat: 53.3474, lon: 83.7784, city: "Barnaul", country: "RU" },
    CityEntry { lat: 52.2870, lon: 104.3050, city: "Irkutsk", country: "RU" },
    CityEntry { lat: 48.4802, lon: 135.0719, city: "Khabarovsk", country: "RU" },
    CityEntry { lat: 43.1155, lon: 131.8855, city: "Vladivostok", country: "RU" },
    CityEntry { lat: 57.6261, lon: 39.8845, city: "Yaroslavl", country: "RU" },
    CityEntry { lat: 54.7104, lon: 20.4522, city: "Kaliningrad", country: "RU" },
    CityEntry { lat: 68.9792, lon: 33.0925, city: "Murmansk", country: "RU" },
    CityEntry { lat: 64.5401, lon: 40.5433, city: "Arkhangelsk", country: "RU" },
    CityEntry { lat: 54.1961, lon: 37.6182, city: "Tula", country: "RU" },
    CityEntry { lat: 54.6269, lon: 39.6916, city: "Ryazan", country: "RU" },
    CityEntry { lat: 51.7727, lon: 55.0988, city: "Orenburg", country: "RU" },
    CityEntry { lat: 55.3547, lon: 86.0861, city: "Kemerovo", country: "RU" },
    CityEntry { lat: 56.4846, lon: 84.9476, city: "Tomsk", country: "RU" },
    CityEntry { lat: 61.2500, lon: 73.4167, city: "Surgut", country: "RU" },
    CityEntry { lat: 42.9849, lon: 47.5047, city: "Makhachkala", country: "RU" },
    CityEntry { lat: 53.9006, lon: 27.5590, city: "Minsk", country: "BY" },
    CityEntry { lat: 52.0976, lon: 23.7341, city: "Brest", country: "BY" },
    CityEntry { lat: 53.6884, lon: 23.8258, city: "Grodno", country: "BY" },
    CityEntry { lat: 51.1694, lon: 71.4491, city: "Astana", country: "KZ" },
    CityEntry { lat: 43.2220, lon: 76.8512, city: "Almaty", country: "KZ" },
    CityEntry { lat: 42.3417, lon: 69.5901, city: "Shymkent", country: "KZ" },
    CityEntry { lat: 49.8047, lon: 73.1094, city: "Karaganda", country: "KZ" },
    CityEntry { lat: 41.2995, lon: 69.2401, city: "Tashkent", country: "UZ" },
    CityEntry { lat: 39.6542, lon: 66.9597, city: "Samarkand", country: "UZ" },
    CityEntry { lat: 42.8746, lon: 74.5698, city: "Bishkek", country: "KG" },
    CityEntry { lat: 40.4093, lon: 49.8671, city: "Baku", country: "AZ" },
    CityEntry { lat: 41.7151, lon: 44.8271, city: "Tbilisi", country: "GE" },
    CityEntry { lat: 41.6168, lon: 41.6367, city: "Batumi", country: "GE" },
    CityEntry { lat: 40.1792, lon: 44.4991, city: "Yerevan", country: "AM" },
    CityEntry { lat: 50.4501, lon: 30.5234, city: "Kyiv", country: "UA" },
    CityEntry { lat: 49.8397, lon: 24.0297, city: "Lviv", country: "UA" },
    CityEntry { lat: 46.4825, lon: 30.7233, city: "Odesa", country: "UA" },
    CityEntry { lat: 47.0105, lon: 28.8638, city: "Chisinau", country: "MD" },
    // Europe
    CityEntry { lat: 51.5074, lon: -0.1278, city: "London", country: "GB" },
    CityEntry { lat: 53.4808, lon: -2.2426, city: "Manchester", country: "GB" },
    CityEntry { lat: 55.9533, lon: -3.1883, city: "Edinburgh", country: "GB" },
    CityEntry { lat: 53.3498, lon: -6.2603, city: "Dublin", country: "IE" },
    CityEntry { lat: 48.8566, lon: 2.3522, city: "Paris", country: "FR" },
    CityEntry { lat: 45.7640, lon: 4.8357, city: "Lyon", country: "FR" },
    CityEntry { lat: 43.2965, lon: 5.3698, city: "Marseille", country: "FR" },
    CityEntry { lat: 43.7102, lon: 7.2620, city: "Nice", country: "FR" },
    CityEntry { lat: 52.5200, lon: 13.4050, city: "Berlin", country: "DE" },
    CityEntry { lat: 48.1351, lon: 11.5820, city: "Munich", country: "DE" },
    CityEntry { lat: 53.5511, lon: 9.9937, city: "Hamburg", country: "DE" },
    CityEntry { lat: 50.1109, lon: 8.6821, city: "Frankfurt", country: "DE" },
    CityEntry { lat: 50.9375, lon: 6.9603, city: "Cologne", country: "DE" },
    CityEntry { lat: 52.3676, lon: 4.9041, city: "Amsterdam", country: "NL" },
    CityEntry { lat: 50.8503, lon: 4.3517, city: "Brussels", country: "BE" },
    CityEntry { lat: 47.3769, lon: 8.5417, city: "Zurich", country: "CH" },
    CityEntry { lat: 46.2044, lon: 6.1432, city: "Geneva", country: "CH" },
    CityEntry { lat: 48.2082, lon: 16.3738, city: "Vienna", country: "AT" },
    CityEntry { lat: 50.0755, lon: 14.4378, city: "Prague", country: "CZ" },
    CityEntry { lat: 52.2297, lon: 21.0122, city: "Warsaw", country: "PL" },
    CityEntry { lat: 50.0647, lon: 19.9450, city: "Krakow", country: "PL" },
    CityEntry { lat: 47.4979, lon: 19.0402, city: "Budapest", country: "HU" },
    CityEntry { lat: 44.4268, lon: 26.1025, city: "Bucharest", country: "RO" },
    CityEntry { lat: 42.6977, lon: 23.3219, city: "Sofia", country: "BG" },
    CityEntry { lat: 44.7866, lon: 20.4489, city: "Belgrade", country: "RS" },
    CityEntry { lat: 41.9028, lon: 12.4964, city: "Rome", country: "IT" },
    CityEntry { lat: 45.4642, lon: 9.1900, city: "Milan", country: "IT" },
    CityEntry { lat: 45.4408, lon: 12.3155, city: "Venice", country: "IT" },
    CityEntry { lat: 43.7696, lon: 11.2558, city: "Florence", country: "IT" },
    CityEntry { lat: 40.8518, lon: 14.2681, city: "Naples", country: "IT" },
    CityEntry { lat: 40.4168, lon: -3.7038, city: "Madrid", country: "ES" },
    CityEntry { lat: 41.3851, lon: 2.1734, city: "Barcelona", country: "ES" },
    CityEntry { lat: 37.3891, lon: -5.9845, city: "Seville", country: "ES" },
    CityEntry { lat: 38.7223, lon: -9.1393, city: "Lisbon", country: "PT" },
    CityEntry { lat: 41.1579, lon: -8.6291, city: "Porto", country: "PT" },
    CityEntry { lat: 37.9838, lon: 23.7275, city: "Athens", country: "GR" },
    CityEntry { lat: 59.3293, lon: 18.0686, city: "Stockholm", country: "SE" },
    CityEntry { lat: 59.9139, lon: 10.7522, city: "Oslo", country: "NO" },
    CityEntry { lat: 55.6761, lon: 12.5683, city: "Copenhagen", country: "DK" },
    CityEntry { lat: 60.1699, lon: 24.9384, city: "Helsinki", country: "FI" },
    CityEntry { lat: 59.4370, lon: 24.7536, city: "Tallinn", country: "EE" },
    CityEntry { lat: 56.9496, lon: 24.1052, city: "Riga", country: "LV" },
    CityEntry { lat: 54.6872, lon: 25.2797, city: "Vilnius", country: "LT" },
    CityEntry { lat: 64.1466, lon: -21.9426, city: "Reykjavik", country: "IS" },
    // Middle East & Turkey
    CityEntry { lat: 41.0082, lon: 28.9784, city: "Istanbul", country: "TR" },
    CityEntry { lat: 39.9334, lon: 32.8597, city: "Ankara", country: "TR" },
    CityEntry { lat: 36.8969, lon: 30.7133, city: "Antalya", country: "TR" },
    CityEntry { lat: 38.4237, lon: 27.1428, city: "Izmir", country: "TR" },
    CityEntry { lat: 25.2048, lon: 55.2708, city: "Dubai", country: "AE" },
    CityEntry { lat: 24.4539, lon: 54.3773, city: "Abu_Dhabi", country: "AE" },
    CityEntry { lat: 25.2854, lon: 51.5310, city: "Doha", country: "QA" },
    CityEntry { lat: 24.7136, lon: 46.6753, city: "Riyadh", country: "SA" },
    CityEntry { lat: 32.0853, lon: 34.7818, city: "Tel_Aviv", country: "IL" },
    CityEntry { lat: 31.7683, lon: 35.2137, city: "Jerusalem", country: "IL" },
    CityEntry { lat: 35.6892, lon: 51.3890, city: "Tehran", country: "IR" },
    // Asia
    CityEntry { lat: 35.6762, lon: 139.6503, city: "Tokyo", country: "JP" },
    CityEntry { lat: 34.6937, lon: 135.5023, city: "Osaka", country: "JP" },
    CityEntry { lat: 35.0116, lon: 135.7681, city: "Kyoto", country: "JP" },
    CityEntry { lat: 43.0618, lon: 141.3545, city: "Sapporo", country: "JP" },
    CityEntry { lat: 37.5665, lon: 126.9780, city: "Seoul", country: "KR" },
    CityEntry { lat: 35.1796, lon: 129.0756, city: "Busan", country: "KR" },
    CityEntry { lat: 39.9042, lon: 116.4074, city: "Beijing", country: "CN" },
    CityEntry { lat: 31.2304, lon: 121.4737, city: "Shanghai", country: "CN" },
    CityEntry { lat: 23.1291, lon: 113.2644, city: "Guangzhou", country: "CN" },
    CityEntry { lat: 22.5431, lon: 114.0579, city: "Shenzhen", country: "CN" },
    CityEntry { lat: 30.5728, lon: 104.0668, city: "Chengdu", country: "CN" },
    CityEntry { lat: 22.3193, lon: 114.1694, city: "Hong_Kong", country: "HK" },
    CityEntry { lat: 25.0330, lon: 121.5654, city: "Taipei", country: "TW" },
    CityEntry { lat: 1.3521, lon: 103.8198, city: "Singapore", country: "SG" },
    CityEntry { lat: 13.7563, lon: 100.5018, city: "Bangkok", country: "TH" },
    CityEntry { lat: 7.8804, lon: 98.3923, city: "Phuket", country: "TH" },
    CityEntry { lat: 18.7883, lon: 98.9853, city: "Chiang_Mai", country: "TH" },
    CityEntry { lat: 3.1390, lon: 101.6869, city: "Kuala_Lumpur", country: "MY" },
    CityEntry { lat: -6.2088, lon: 106.8456, city: "Jakarta", country: "ID" },
    CityEntry { lat: -8.4095, lon: 115.1889, city: "Bali", country: "ID" },
    CityEntry { lat: 21.0285, lon: 105.8542, city: "Hanoi", country: "VN" },
    CityEntry { lat: 10.8231, lon: 106.6297, city: "Ho_Chi_Minh", country: "VN" },
    CityEntry { lat: 14.5995, lon: 120.9842, city: "Manila", country: "PH" },
    CityEntry { lat: 28.6139, lon: 77.2090, city: "New_Delhi", country: "IN" },
    CityEntry { lat: 19.0760, lon: 72.8777, city: "Mumbai", country: "IN" },
    CityEntry { lat: 12.9716, lon: 77.5946, city: "Bengaluru", country: "IN" },
    // Americas
    CityEntry { lat: 40.7128, lon: -74.0060, city: "New_York", country: "US" },
    CityEntry { lat: 34.0522, lon: -118.2437, city: "Los_Angeles", country: "US" },
    CityEntry { lat: 41.8781, lon: -87.6298, city: "Chicago", country: "US" },
    CityEntry { lat: 37.7749, lon: -122.4194, city: "San_Francisco", country: "US" },
    CityEntry { lat: 47.6062, lon: -122.3321, city: "Seattle", country: "US" },
    CityEntry { lat: 25.7617, lon: -80.1918, city: "Miami", country: "US" },
    CityEntry { lat: 36.1699, lon: -115.1398, city: "Las_Vegas", country: "US" },
    CityEntry { lat: 42.3601, lon: -71.0589, city: "Boston", country: "US" },
    CityEntry { lat: 38.9072, lon: -77.0369, city: "Washington", country: "US" },
    CityEntry { lat: 30.2672, lon: -97.7431, city: "Austin", country: "US" },
    CityEntry { lat: 39.7392, lon: -104.9903, city: "Denver", country: "US" },
    CityEntry { lat: 21.3069, lon: -157.8583, city: "Honolulu", country: "US" },
    CityEntry { lat: 43.6532, lon: -79.3832, city: "Toronto", country: "CA" },
    CityEntry { lat: 49.2827, lon: -123.1207, city: "Vancouver", country: "CA" },
    CityEntry { lat: 45.5017, lon: -73.5673, city: "Montreal", country: "CA" },
    CityEntry { lat: 19.4326, lon: -99.1332, city: "Mexico_City", country: "MX" },
    CityEntry { lat: 21.1619, lon: -86.8515, city: "Cancun", country: "MX" },
    CityEntry { lat: -23.5505, lon: -46.6333, city: "Sao_Paulo", country: "BR" },
    CityEntry { lat: -22.9068, lon: -43.1729, city: "Rio_de_Janeiro", country: "BR" },
    CityEntry { lat: -34.6037, lon: -58.3816, city: "Buenos_Aires", country: "AR" },
    CityEntry { lat: -33.4489, lon: -70.6693, city: "Santiago", country: "CL" },
    CityEntry { lat: 4.7110, lon: -74.0721, city: "Bogota", country: "CO" },
    CityEntry { lat: -12.0464, lon: -77.0428, city: "Lima", country: "PE" },
    // Africa & Oceania
    CityEntry { lat: 30.0444, lon: 31.2357, city: "Cairo", country: "EG" },
    CityEntry { lat: 27.2579, lon: 33.8116, city: "Hurghada", country: "EG" },
    CityEntry { lat: 27.9158, lon: 34.3299, city: "Sharm_El_Sheikh", country: "EG" },
    CityEntry { lat: 33.5731, lon: -7.5898, city: "Casablanca", country: "MA" },
    CityEntry { lat: 31.6295, lon: -7.9811, city: "Marrakesh", country: "MA" },
    CityEntry { lat: -33.9249, lon: 18.4241, city: "Cape_Town", country: "ZA" },
    CityEntry { lat: -26.2041, lon: 28.0473, city: "Johannesburg", country: "ZA" },
    CityEntry { lat: -1.2921, lon: 36.8219, city: "Nairobi", country: "KE" },
    CityEntry { lat: -33.8688, lon: 151.2093, city: "Sydney", country: "AU" },
    CityEntry { lat: -37.8136, lon: 144.9631, city: "Melbourne", country: "AU" },
    CityEntry { lat: -27.4698, lon: 153.0251, city: "Brisbane", country: "AU" },
    CityEntry { lat: -36.8485, lon: 174.7633, city: "Auckland", country: "NZ" },
];

fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = 6371.0_f64;
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let a = (dlat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlon / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    r * c
}

pub fn lookup_nearest_city(lat: f64, lon: f64) -> Option<(&'static str, &'static str)> {
    if !lat.is_finite() || !lon.is_finite() {
        return None;
    }
    let mut best: Option<(&CityEntry, f64)> = None;
    for entry in CITIES {
        let d = haversine_km(lat, lon, entry.lat as f64, entry.lon as f64);
        if best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((entry, d));
        }
    }
    match best {
        Some((entry, dist)) if dist <= 120.0 => Some((entry.city, entry.country)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_city_lookup() {
        assert_eq!(lookup_nearest_city(55.75, 37.62), Some(("Moscow", "RU")));
        assert_eq!(lookup_nearest_city(51.17, 71.45), Some(("Astana", "KZ")));
        assert_eq!(lookup_nearest_city(35.68, 139.65), Some(("Tokyo", "JP")));
        assert_eq!(lookup_nearest_city(0.0, 0.0), None);
    }
}
